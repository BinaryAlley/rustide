//! Tests of `rustide-cli mcp` started in a folder with files that somebody else has made, as in a repository that was just cloned: an agent without any
//! permission lists the kinds of projects, and nothing that lies there may run for it (NEWPROJ-097, NEWPROJ-114 and NEWPROJ-115). They run the program itself
//! with the real language host and the .NET SDK. Run `dotnet build host` first.

use std::{
    env::{self, consts::EXE_SUFFIX},
    ffi::OsString,
    fs,
    io::{self, BufRead as _, BufReader, Write as _},
    path::{Path, PathBuf},
    process::Stdio,
    thread,
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    mcp_switch::write_settings,
    rustide_cli_program::rustide_cli,
    workbench_over_mcp::{tool_call, tool_result},
};

/// The request that begins a session.
const INITIALIZE: &str =
    r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#;

/// A `global.json` that names a folder beside it as the only place of its SDK.
const BRINGS_AN_SDK: &str = r#"{ "sdk": { "version": "11.0.999", "paths": [ "own" ] } }"#;

/// How long the host may take. It is started for the test, on a computer that may be busy.
const WAIT_LIMIT: Duration = Duration::from_secs(150);

/// Starts `rustide-cli mcp` in the folder `started`, with `path` as its `PATH`, has it list the kinds for the folder `asked` as an agent without permissions,
/// and returns the state of the kinds once the listing has ended.
///
/// # Errors
///
/// Returns why the program could not be started or did not answer, or that it refused to list.
fn kinds_listed_from(started: &Path, asked: &Path, path: OsString) -> io::Result<Value> {
    let configuration = tempfile::tempdir()?;
    write_settings(configuration.path(), &json!({ "mcp.enabled": true }))?;
    let built = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../host/Rustide.Host/bin/Debug/net11.0/Rustide.Host.dll");
    let host = env::var_os("RUSTIDE_HOST_PATH").map_or(built, PathBuf::from);
    if !host.exists() {
        return Err(io::Error::other("the host is not built; run `dotnet build host` first"));
    }
    let mut command = rustide_cli();
    for variable in ["XDG_CONFIG_HOME", "XDG_STATE_HOME", "XDG_RUNTIME_DIR", "XDG_CACHE_HOME"] {
        command.env(variable, configuration.path());
    }
    command.args(["mcp", "--allow"]).arg(asked).current_dir(started);
    command.env("PATH", path).env("RUSTIDE_HOST_PATH", host).env_remove("RUSTIDE_DOTNET").env_remove("DOTNET_HOST_PATH");
    let mut process = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    let (Some(mut input), Some(output)) = (process.stdin.take(), process.stdout.take()) else {
        return Err(io::Error::other("the program has no pipes"));
    };
    let mut answers = BufReader::new(output).lines();
    let mut ask = |request: &str, id: u32| -> io::Result<Option<Value>> {
        writeln!(input, "{request}")?;
        Ok(answers
            .by_ref()
            .map_while(Result::ok)
            .filter_map(|line| serde_json::from_str::<Value>(&line).ok())
            .find(|answer| answer.get("id") == Some(&json!(id))))
    };
    ask(INITIALIZE, 1)?;
    let listing = tool_result(ask(&tool_call(2, "command_new-project_list-kinds", &json!({ "folder": asked })).to_string(), 2)?.as_ref());
    if listing.1 {
        return Err(io::Error::other(format!("listing needs no permission: {listing:?}")));
    }
    let deadline = Instant::now() + WAIT_LIMIT;
    let mut id = 3;
    let kinds = loop {
        let (kinds, _) = tool_result(ask(&tool_call(id, "state_new-project_kinds", &json!({})).to_string(), id)?.as_ref());
        if kinds.get("result") != Some(&json!("running")) || Instant::now() > deadline {
            break kinds;
        }
        id += 1;
        thread::park_timeout(Duration::from_millis(50));
    };
    drop(input);
    process.wait()?;
    Ok(kinds)
}

/// Makes a folder with a `global.json` that brings an SDK along. Its library is no library, so an SDK of that folder could list nothing.
///
/// # Errors
///
/// Returns why the folder could not be made.
fn folder_with_an_sdk() -> io::Result<TempDir> {
    let folder = tempfile::tempdir()?;
    let own = folder.path().join("own").join("sdk").join("11.0.999");
    fs::create_dir_all(&own)?;
    for name in ["dotnet.dll", "MSBuild.dll", "Microsoft.Build.dll"] {
        fs::write(own.join(name), "no library")?;
    }
    fs::write(folder.path().join("global.json"), BRINGS_AN_SDK)?;
    Ok(folder)
}
/// Covers NEWPROJ-114: started in the folder and asked about it, the whole way through the program.
#[test]
fn serve_mcp_when_its_folder_brings_an_sdk_should_refuse_to_list_the_kinds() {
    // Arrange
    let folder = folder_with_an_sdk().expect("the folder can be made");

    // Act
    let kinds = kinds_listed_from(folder.path(), folder.path(), env::var_os("PATH").unwrap_or_default()).expect("the program answers");

    // Assert
    assert_eq!(kinds["result"], json!("failed"), "{kinds}");
    assert!(kinds.to_string().contains("only with an installed SDK"), "{kinds}");
}

/// Covers NEWPROJ-115: the folder in which the program was started counts for nothing when another one is asked about.
#[test]
fn serve_mcp_when_another_folder_is_asked_about_should_list_with_the_installed_sdk() {
    // Arrange
    let folder = folder_with_an_sdk().expect("the folder can be made");
    let asked = tempfile::tempdir().expect("a temporary folder can be created");

    // Act
    let kinds = kinds_listed_from(folder.path(), asked.path(), env::var_os("PATH").unwrap_or_default()).expect("the program answers");

    // Assert
    assert_eq!(kinds["result"], json!("succeeded"), "{kinds}");
    assert_ne!(kinds["sdkVersion"], json!("11.0.999"), "{kinds}");
}

/// Covers NEWPROJ-115: a `dotnet` that lies in the folder in which the program was started is not the one that runs the host, also when the `PATH` names a
/// folder that counts from the current one. On Windows such a `dotnet` is found there and started. The one here is no .NET, so it lists nothing.
#[test]
fn serve_mcp_when_the_path_names_the_current_folder_should_not_run_the_dotnet_in_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let real = env::var_os("PATH").unwrap_or_default();
    let path = env::join_paths([PathBuf::from(".")].into_iter().chain(env::split_paths(&real))).expect("the folders can be joined");

    let before = kinds_listed_from(folder.path(), folder.path(), path.clone()).expect("the program answers");
    fs::copy(rustide_cli().get_program(), folder.path().join(format!("dotnet{EXE_SUFFIX}"))).expect("a program can be copied");

    // Act
    let kinds = kinds_listed_from(folder.path(), folder.path(), path).expect("the program answers");

    // Assert
    assert_eq!(before["result"], json!("succeeded"), "without the program in the folder: {before}");
    assert_eq!(kinds["result"], json!("succeeded"), "{kinds}");
}
