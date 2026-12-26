//! The [`HostLaunchOptions`] type.

use std::{
    env,
    io::{BufRead, BufReader},
    path::{self, Path, PathBuf},
    process::{Command, Stdio},
    thread,
};

use rustide_platform::ProcessTree;

use crate::{HostConnection, WorkspaceError, host_connection::end_host};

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
    /// Creates options that run `host_assembly_path` with `dotnet_path`. The assembly is an absolute path, and so is the program unless it is only a name for the
    /// `PATH`: the host starts in the folder of its assembly, from which another path would count.
    pub const fn new(dotnet_path: PathBuf, host_assembly_path: PathBuf) -> Self {
        Self { dotnet_path, host_assembly_path, mode: None }
    }

    /// Returns the options for this process: `dotnet` from `RUSTIDE_DOTNET` or else the `PATH`, and the host assembly
    /// from `RUSTIDE_HOST_PATH` or else `host/Rustide.Host.dll` next to the running program.
    pub fn from_environment() -> Self {
        let dotnet_path = env::var_os("RUSTIDE_DOTNET").map_or_else(|| PathBuf::from("dotnet"), PathBuf::from);
        let host_assembly_path = env::var_os("RUSTIDE_HOST_PATH").map_or_else(
            || {
                let program_folder = env::current_exe().ok().and_then(|program| program.parent().map(Path::to_path_buf)).unwrap_or_default();
                program_folder.join("host").join("Rustide.Host.dll")
            },
            PathBuf::from,
        );
        Self::new(from_every_folder(dotnet_path), path::absolute(&host_assembly_path).unwrap_or(host_assembly_path))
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
    /// Returns [`WorkspaceError::HostStartFailed`] when the host cannot be started.
    pub fn spawn(&self) -> Result<HostConnection, WorkspaceError> {
        let (process, streams) = ProcessTree::spawn(&mut self.command()).map_err(|error| WorkspaceError::HostStartFailed {
            reason: format!("{} {}: {error}", self.dotnet_path.display(), self.host_assembly_path.display()),
        })?;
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

    /// Returns the folder of the host's assembly, in which the host starts (NEWPROJ-115): files of the folder in which Rustide was started, such as a `global.json`
    /// that names an SDK beside it, must not count for the host. Without such a folder this is the assembly, in which nothing starts.
    fn host_folder(&self) -> PathBuf {
        let assembly = path::absolute(&self.host_assembly_path).ok();
        assembly.as_deref().and_then(Path::parent).map_or_else(|| self.host_assembly_path.clone(), Path::to_path_buf)
    }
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
