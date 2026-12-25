//! Unit tests for [`AddedProject`]: what is refused, in both formats of a solution file (NEWPROJ-051).

use std::path::{Path, PathBuf, absolute};

use crate::{
    ProjectAdditionError, ProjectConfigurations,
    added_project::{AddedProject, separator_of},
};

/// The two formats, each with a solution that has the project App and the solution folder `src` with the project Lib.
const SOLUTIONS: [(&str, &str); 2] = [
    (
        "Demo.sln",
        concat!(
            "Project(\"{FAE04EC0-301F-11D3-BF4B-00C04F79EFBC}\") = \"App\", \"App\\App.csproj\", \"{11111111-1111-1111-1111-111111111111}\"\n",
            "EndProject\n",
            "Project(\"{2150E333-8FDC-42A3-9474-1A3956D46DE8}\") = \"src\", \"src\", \"{22222222-2222-2222-2222-222222222222}\"\n",
            "EndProject\n",
            "Project(\"{FAE04EC0-301F-11D3-BF4B-00C04F79EFBC}\") = \"Lib\", \"Lib\\Lib.csproj\", \"{33333333-3333-3333-3333-333333333333}\"\n",
            "EndProject\n",
            "Global\n",
            "\tGlobalSection(NestedProjects) = preSolution\n",
            "\t\t{33333333-3333-3333-3333-333333333333} = {22222222-2222-2222-2222-222222222222}\n",
            "\tEndGlobalSection\n",
            "EndGlobal\n",
        ),
    ),
    (
        "Demo.slnx",
        "<Solution>\n  <Folder Name=\"/src/\">\n    <Project Path=\"Lib/Lib.csproj\" />\n  </Folder>\n  <Project Path=\"App/App.csproj\" />\n</Solution>\n",
    ),
];

/// Returns the absolute path of `relative` in the solution's folder.
fn in_folder(relative: &str) -> PathBuf {
    absolute(Path::new("/work/Demo").join(relative)).expect("the path can be made absolute")
}

/// Returns the project at `path`, for the solution folder `solution_folder`, with the usual configurations.
fn project(path: PathBuf, solution_folder: &[&str]) -> AddedProject {
    AddedProject { path, solution_folder: solution_folder.iter().map(|name| (*name).to_owned()).collect(), configurations: ProjectConfigurations::default() }
}

/// Covers NEWPROJ-051: a project that is there already is refused by its name, also when its path is written in another way.
#[test]
fn add_to_when_the_project_is_there_already_should_refuse_it() {
    let mut spellings = vec![in_folder("App/App.csproj"), in_folder("").join("Lib").join("..").join("App").join("App.csproj")];
    if cfg!(windows) {
        spellings.push(in_folder("app/APP.CsProj"));
    }
    for (file, text) in SOLUTIONS {
        for path in &spellings {
            // Act
            let result = project(path.clone(), &["src"]).add_to(&in_folder(file), text);

            // Assert
            let error = result.expect_err("the project is there already");
            assert!(matches!(error, ProjectAdditionError::AlreadyThere { .. }), "{file}, {path:?}: {error:?}");
            assert!(error.to_string().to_lowercase().starts_with("app is in the solution already"), "{error}");
        }
    }
}

/// Covers NEWPROJ-051 and the edge case of the same name: another project that is called the same is refused, wherever in the solution the first one is.
#[test]
fn add_to_when_another_project_has_the_name_should_refuse_it() {
    for (file, text) in SOLUTIONS {
        for (name, solution_folder) in [("App", [].as_slice()), ("App", ["src"].as_slice()), ("Lib", [].as_slice())] {
            // Act
            let result = project(in_folder(&format!("Other/{name}.csproj")), solution_folder).add_to(&in_folder(file), text);

            // Assert
            assert_eq!(result, Err(ProjectAdditionError::SameName { name: name.to_owned() }), "{file}, {solution_folder:?}");
        }
    }
}

/// Covers NEWPROJ-050: a file that is no project, or of a kind that Rustide does not know, is refused by its name.
#[test]
fn add_to_when_the_file_is_no_known_project_should_refuse_it() {
    for (file, text) in SOLUTIONS {
        for name in ["notes.txt", "App.wixproj", "csproj"] {
            // Act
            let result = project(in_folder(name), &[]).add_to(&in_folder(file), text);

            // Assert
            assert_eq!(result, Err(ProjectAdditionError::UnknownKind { file: name.to_owned() }), "{file}");
            assert!(!AddedProject::is_project_file(Path::new(name)), "{name}");
        }
    }
    assert!(AddedProject::is_project_file(Path::new("App.CSPROJ")));
}

/// Covers NEWPROJ-002: a solution folder that the solution does not have is refused by its name.
#[test]
fn add_to_when_there_is_no_such_solution_folder_should_refuse_it() {
    for (file, text) in SOLUTIONS {
        // Act
        let result = project(in_folder("New.csproj"), &["src", "gone"]).add_to(&in_folder(file), text);

        // Assert
        assert_eq!(result, Err(ProjectAdditionError::NoSuchFolder { folder: "src/gone".to_owned() }), "{file}");
    }
}

/// Covers FILEOP-090: a path with a control character is refused, since it would break the lines of the file.
#[test]
fn add_to_when_the_path_has_a_control_character_should_refuse_it() {
    for (file, text) in SOLUTIONS {
        // Act
        let result = project(in_folder("a\nb.csproj"), &[]).add_to(&in_folder(file), text);

        // Assert
        assert!(matches!(result, Err(ProjectAdditionError::UnwritablePath { .. })), "{file}: {result:?}");
    }
}

/// Covers NEWPROJ-044: a text that is no solution file is left alone.
#[test]
fn add_to_when_the_text_is_no_solution_should_say_so() {
    // Act
    let result = project(in_folder("New.csproj"), &[]).add_to(&in_folder("Demo.slnx"), "<Project />");

    // Assert
    assert!(matches!(result, Err(ProjectAdditionError::Unusable { .. })), "{result:?}");
}

/// Covers NEWPROJ-050: a project on another drive has no relative path, so its whole path is written.
#[cfg(windows)]
#[test]
fn add_to_when_the_project_is_on_another_drive_should_write_the_whole_path() {
    for (file, text) in SOLUTIONS {
        // Act
        let added = project(PathBuf::from("Q:\\Far\\Far.csproj"), &[]).add_to(&PathBuf::from("P:\\Demo").join(file), text);

        // Assert
        assert!(added.as_ref().is_ok_and(|edited| edited.contains("\"Q:\\Far\\Far.csproj\"")), "{file}: {added:?}");
    }
}

/// Covers FILEOP-093: the first path with a separator decides, and without one the usual separator stays.
#[test]
fn separator_of_when_paths_have_one_or_none_should_return_the_first_or_the_usual() {
    // Assert
    assert_eq!(separator_of(["App.csproj", "a/b.csproj", "a\\c.csproj"].into_iter(), "\\"), "/");
    assert_eq!(separator_of(["App.csproj", "a\\c.csproj"].into_iter(), "/"), "\\");
    assert_eq!(separator_of(["App.csproj"].into_iter(), "/"), "/");
}
