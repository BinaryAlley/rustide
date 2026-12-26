//! End-to-end tests of the solution files that projects were added to, with the .NET SDK. They need no network.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::Command,
};

use rustide_workspace::{AddedProject, ProjectConfigurations, ProjectMapping, ProjectSelection, SolutionConfigurations, edit_solution_file};

/// An empty solution in the older format, with the platforms Any CPU and x64.
const TEXT_SOLUTION: &str = concat!(
    "\r\nMicrosoft Visual Studio Solution File, Format Version 12.00\r\n",
    "Project(\"{2150E333-8FDC-42A3-9474-1A3956D46DE8}\") = \"src\", \"src\", \"{22222222-2222-2222-2222-222222222222}\"\r\nEndProject\r\n",
    "Global\r\n\tGlobalSection(SolutionConfigurationPlatforms) = preSolution\r\n",
    "\t\tDebug|Any CPU = Debug|Any CPU\r\n\t\tDebug|x64 = Debug|x64\r\n",
    "\tEndGlobalSection\r\nEndGlobal\r\n",
);

/// The same in the newer format.
const XML_SOLUTION: &str = concat!(
    "<Solution>\n  <Configurations>\n    <BuildType Name=\"Debug\" />\n    <Platform Name=\"Any CPU\" />\n    <Platform Name=\"x64\" />\n",
    "  </Configurations>\n  <Folder Name=\"/src/\" />\n</Solution>\n",
);

/// Runs the .NET SDK's program with `arguments` in `folder` and returns what it wrote.
///
/// # Errors
///
/// Returns what went wrong, with what the program wrote.
fn run_dotnet(folder: &Path, arguments: &[&str]) -> Result<String, String> {
    let dotnet = env::var_os("RUSTIDE_DOTNET").map_or_else(|| PathBuf::from("dotnet"), PathBuf::from);
    let output = Command::new(dotnet).args(arguments).current_dir(folder).output().map_err(|error| format!("the .NET SDK could not be started: {error}"))?;
    let written = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    if output.status.success() { Ok(written) } else { Err(written) }
}

/// Writes a library with the property `more` as the project file `file` into `folder` and returns its path.
///
/// # Errors
///
/// Returns why something cannot be written.
fn write_library(folder: &Path, file: &str, more: &str) -> io::Result<PathBuf> {
    fs::create_dir_all(folder)?;
    fs::write(folder.join("Code.cs"), "public class Code;")?;
    let properties = format!("<PropertyGroup><TargetFramework>net11.0</TargetFramework><AssemblyName>Built</AssemblyName>{more}</PropertyGroup>");
    let path = folder.join(file);
    fs::write(&path, format!("<Project Sdk=\"Microsoft.NET.Sdk\">{properties}</Project>"))?;
    Ok(path)
}

/// Covers NEWPROJ-044, NEWPROJ-002 and NEWPROJ-050: the SDK lists the added projects, one of them outside the solution's folder and with a name that XML has to
/// escape, and builds each with the platform that it has.
#[test]
fn add_to_when_projects_were_added_should_be_listed_and_built_by_the_sdk() {
    for (file, text) in [("Shop.sln", TEXT_SOLUTION), ("Shop.slnx", XML_SOLUTION)] {
        // Arrange
        let root = tempfile::tempdir().expect("a temporary folder can be created");
        let folder = root.path().join("Shop");
        fs::create_dir_all(&folder).expect("the folder can be created");
        fs::write(root.path().join("nuget.config"), "<configuration><packageSources><clear /></packageSources></configuration>").expect("it can be written");
        let plain = write_library(&root.path().join("Other Things"), "Salt & Pepper.csproj", "").expect("the project can be written");
        let wide = write_library(&folder.join("Wide"), "Wide.csproj", "<Platforms>x64;AnyCPU</Platforms>").expect("the project can be written");

        // Act
        let mut edited = text.to_owned();
        for (path, solution_folder) in [(&plain, Vec::new()), (&wide, vec!["src".to_owned()])] {
            let project = AddedProject { path: path.clone(), solution_folder, configurations: ProjectConfigurations::read(path) };
            edited = project.add_to(&folder.join(file), &edited).expect("the project can be added");
        }
        fs::write(folder.join(file), &edited).expect("the solution can be written");
        let listed = run_dotnet(&folder, &["sln", file, "list"]);
        let arguments = ["build", file, "--nologo", "--disable-build-servers", "-nodeReuse:false", "-maxcpucount:4", "-c", "Debug", "-p:Platform=x64"];
        let built = run_dotnet(&folder, &arguments);

        // Assert
        let listed = listed.expect("the SDK reads the solution").replace('\\', "/");
        assert!(listed.contains("Other Things/Salt & Pepper.csproj") && listed.contains("Wide/Wide.csproj"), "{file}: {listed}");
        assert!(built.is_ok(), "{file}: {built:?}\n{edited}");
        assert!(root.path().join("Other Things/bin/Debug/net11.0/Built.dll").exists(), "{file}: the plain project is built for any processor\n{edited}");
        assert!(folder.join("Wide/bin/x64/Debug/net11.0/Built.dll").exists(), "{file}: the other one is built for its x64\n{edited}");
    }
}

/// Covers BUILDCONFIG-050: the SDK builds a project for the platform that the Configuration Manager has written for it, also when it is that of the solution.
#[test]
fn edit_solution_file_when_a_project_has_the_platform_of_the_solution_should_be_built_for_it() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    fs::write(root.path().join("nuget.config"), "<configuration><packageSources><clear /></packageSources></configuration>").expect("it can be written");
    let project = write_library(&root.path().join("Wide"), "Wide.csproj", "<Platforms>x64;AnyCPU</Platforms>").expect("the project can be written");
    let path = root.path().join("Shop.slnx");
    let selection = ProjectSelection { configuration: "Debug".to_owned(), platform: "x64".to_owned(), is_built: true };
    let mapping = ProjectMapping::new([("Debug".to_owned(), "x64".to_owned(), selection)]);
    let configurations = SolutionConfigurations::new(vec!["Debug".to_owned()], vec!["x64".to_owned()], [(project, mapping)].into());

    // Act
    let edited = edit_solution_file(&path, "<Solution>\n  <Project Path=\"Wide/Wide.csproj\" />\n</Solution>\n", &configurations).expect("it can be edited");
    fs::write(&path, &edited).expect("the solution can be written");
    let arguments = ["build", "Shop.slnx", "--nologo", "--disable-build-servers", "-nodeReuse:false", "-maxcpucount:4", "-c", "Debug", "-p:Platform=x64"];
    let built = run_dotnet(root.path(), &arguments);

    // Assert
    assert!(built.is_ok(), "{built:?}\n{edited}");
    assert!(root.path().join("Wide/bin/x64/Debug/net11.0/Built.dll").exists(), "the project is built for its x64\n{edited}");
}
