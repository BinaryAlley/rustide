//! The [`HostLaunchOptions`] type.

use std::{
    env,
    ffi::OsString,
    fmt::Display,
    io::{BufRead, BufReader},
    path::{self, Path, PathBuf},
    process::{Command, Stdio},
    thread,
};

use rustide_platform::ProcessTree;

use crate::{HostConnection, WorkspaceError, find_program, host_connection::end_host};

/// The environment variables a launched language host must not inherit: they would point it at another .NET or
/// MSBuild than the one the solution's own folder chooses.
const VARIABLES_NOT_INHERITED: [&str; 6] =
    ["DOTNET_ROOT", "DOTNET_MULTILEVEL_LOOKUP", "MSBUILD_EXE_PATH", "MSBuildExtensionsPath", "MSBuildSDKsPath", "MSBUILDNOINPROCNODE"];

/// The argument that makes the host build one solution instead of running the language services.
const BUILD_MODE: &str = "build";

/// The argument that makes the host find or run tests instead of running the language services.
const TEST_MODE: &str = "test";

/// The argument that makes the host list the kinds of projects or create a project instead of running the language services.
const PROJECTS_MODE: &str = "projects";

/// The argument that makes the host ask about packages instead of running the language services.
const PACKAGES_MODE: &str = "packages";

/// The argument that makes the host read a dump instead of running the language services.
const DUMP_MODE: &str = "dump";

/// How to start the language host: which `dotnet` runs it, where its assembly is, and what it is started for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostLaunchOptions {
    /// The `dotnet` program that runs the host.
    dotnet_path: PathBuf,
    /// The host's assembly, `Rustide.Host.dll`.
    host_assembly_path: PathBuf,
    /// The argument that says what the host does instead of running the language services, or `None` when it runs them.
    mode: Option<&'static str>,
}

impl HostLaunchOptions {
    /// Creates options that run `host_assembly_path` with `dotnet_path`. The assembly is an absolute path, and so is the program unless it is only a name for
    /// the `PATH`: the host starts in the folder of its assembly, from which another path would count.
    pub const fn new(dotnet_path: PathBuf, host_assembly_path: PathBuf) -> Self {
        Self { dotnet_path, host_assembly_path, mode: None }
    }

    /// Returns the options for this process: `dotnet` from `RUSTIDE_DOTNET` or else the `PATH`, and the host assembly
    /// from `RUSTIDE_HOST_PATH` or else `host/Rustide.Host.dll` next to the running program. When the system does not say where that is, [`Self::spawn`] fails.
    pub fn from_environment() -> Self {
        let dotnet_path = env::var_os("RUSTIDE_DOTNET").map_or_else(|| PathBuf::from("dotnet"), PathBuf::from);
        Self::new(from_every_folder(dotnet_path), host_assembly_from(env::var_os("RUSTIDE_HOST_PATH"), env::current_exe().ok()))
    }

    /// Returns the options that start the same program for one build, in a process of its own (BUILDBASE-021). Such a host takes one
    /// [`rustide_host_protocol::BuildSolutionRequest`] and nothing else.
    #[must_use]
    pub fn for_builds(self) -> Self {
        Self { mode: Some(BUILD_MODE), ..self }
    }

    /// Returns the options that start the same program to find or to run tests, in a process of its own (TESTEXP-120). Such a host takes one
    /// [`rustide_host_protocol::DiscoverTestsRequest`] or one [`rustide_host_protocol::RunTestsRequest`] and nothing else.
    #[must_use]
    pub fn for_tests(self) -> Self {
        Self { mode: Some(TEST_MODE), ..self }
    }

    /// Returns the options that start the same program to list the kinds of projects or to create one, in a process of its own (NEWPROJ-080). Such a host takes
    /// one [`rustide_host_protocol::ListProjectKindsRequest`] or one [`rustide_host_protocol::CreateProjectRequest`] and nothing else.
    #[must_use]
    pub fn for_projects(self) -> Self {
        Self { mode: Some(PROJECTS_MODE), ..self }
    }

    /// Returns the options that start the same program to ask about packages, in a process of its own (NUGET-045). Such a host takes any number of the
    /// requests about packages, such as [`rustide_host_protocol::SearchPackagesRequest`], and nothing else, so a [`crate::LanguageHostClient`] can hold it.
    #[must_use]
    pub fn for_packages(self) -> Self {
        Self { mode: Some(PACKAGES_MODE), ..self }
    }

    /// Returns the options that start the same program to read a dump, in a process of its own (MEMPROF-113). Such a host takes one
    /// [`rustide_host_protocol::ReadDumpRequest`] and nothing else.
    #[must_use]
    pub fn for_dumps(self) -> Self {
        Self { mode: Some(DUMP_MODE), ..self }
    }

    /// Returns the `dotnet` program that runs the host.
    pub fn dotnet_path(&self) -> &Path {
        &self.dotnet_path
    }

    /// Returns the host's assembly.
    pub fn host_assembly_path(&self) -> &Path {
        &self.host_assembly_path
    }

    /// Starts the host as a tree of processes, forwarding its standard error to the log, and returns the connection to it.
    ///
    /// # Errors
    ///
    /// Returns [`WorkspaceError::HostStartFailed`] when the host cannot be started, also because nobody knows where it is.
    pub fn spawn(&self) -> Result<HostConnection, WorkspaceError> {
        let start_failed = |reason: &dyn Display| WorkspaceError::HostStartFailed {
            reason: format!("{} {}: {reason}", self.dotnet_path.display(), self.host_assembly_path.display()),
        };
        let dotnet_path = find_program(&self.dotnet_path).ok_or_else(|| start_failed(&"program not found"))?;
        // Only `host_assembly_from` gives such a path, when it knows no folder.
        if self.host_assembly_path.is_relative() && self.host_assembly_path.components().count() > 1 {
            return Err(start_failed(&"the system does not say where Rustide's program is, beside which the language host lies"));
        }
        let mut command = Self { dotnet_path, ..self.clone() }.command();
        let (process, streams) = ProcessTree::spawn(&mut command).map_err(|error| start_failed(&error))?;
        let (Some(stdout), Some(stdin), Some(stderr)) = (streams.stdout, streams.stdin, streams.stderr) else {
            end_host(Some(&process));
            return Err(WorkspaceError::HostStartFailed { reason: "the host's standard streams are not available".to_owned() });
        };
        let logged = thread::Builder::new().name("language host log".to_owned()).spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                tracing::debug!(target: "language_host", "{line}");
            }
        });
        if let Err(error) = logged {
            tracing::warn!(%error, "cannot read the language host's log");
        }
        Ok(HostConnection { reader: Box::new(BufReader::new(stdout)), writer: Box::new(stdin), process: Some(process) })
    }

    /// Returns the command that starts the host, with its standard streams piped, ready to spawn.
    pub(crate) fn command(&self) -> Command {
        let mut command = Command::new(&self.dotnet_path);
        command.arg(&self.host_assembly_path).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        for variable in VARIABLES_NOT_INHERITED {
            command.env_remove(variable);
        }
        if let Some(mode) = self.mode {
            command.arg(mode);
        }
        command.current_dir(self.host_folder());
        command
    }

    /// Returns the folder of the host's assembly, in which the host starts (NEWPROJ-115): files of the folder in which Rustide was started, such as a
    /// `global.json` that names an SDK beside it, must not count for the host. Without such a folder this is the assembly, in which nothing starts.
    fn host_folder(&self) -> PathBuf {
        let assembly = path::absolute(&self.host_assembly_path).ok();
        assembly.as_deref().and_then(Path::parent).map_or_else(|| self.host_assembly_path.clone(), Path::to_path_buf)
    }
}

/// Returns the host's assembly: the file that `variable`, the value of `RUSTIDE_HOST_PATH`, names, or else `host/Rustide.Host.dll` in the folder of `program`,
/// Rustide's own. The path is relative only when nobody knows that folder, and then nothing may be started from it (NEWPROJ-115).
fn host_assembly_from(variable: Option<OsString>, program: Option<PathBuf>) -> PathBuf {
    if let Some(named) = variable.map(PathBuf::from) {
        return path::absolute(&named).unwrap_or(named);
    }
    let program_folder = program.and_then(|program| program.parent().map(Path::to_path_buf)).unwrap_or_default();
    program_folder.join("host").join("Rustide.Host.dll")
}

/// Returns `program` so that it means the same from every folder. A name without a folder does already, because it is looked for in the `PATH`.
fn from_every_folder(program: PathBuf) -> PathBuf {
    if program.components().count() < 2 {
        return program;
    }
    path::absolute(&program).unwrap_or(program)
}

#[cfg(test)]
#[path = "../tests/unit/host_launch_options.rs"]
mod tests;
