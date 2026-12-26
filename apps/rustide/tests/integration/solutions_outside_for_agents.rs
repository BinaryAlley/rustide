//! Integration tests for what an AI agent learns of a solution file outside its folders now that the pairs of its projects are read from it (BUILDCONFIG-024 of
//! specs/build/configurations.md, MCPOPTIONS-059 and MCPOPTIONS-062 of specs/options/mcp-page.md): nothing, whatever stands in the file.

use std::{error::Error, fs};

use rustide_automation::{AutomationRequest, AutomationResponse, RunOutcome};
use rustide_user_interface::LanguageHost;
use rustide_workspace::fixtures::{FakeLanguageHost, SolutionOnDisk};

use crate::mcp_shell::{Agent, McpShell, settings_with};

/// The solution file outside, in a folder that no agent of these tests was given.
const OUTSIDE: &str = "Outside/Zebra.slnx";

/// The names in a solution file that no agent may find anywhere: its own, its project's and those of its pairs.
const SECRETS: [&str; 4] = ["Zebra", "Okapi", "Stealth", "Quagga"];

/// A solution file whose project has another pair than the solution.
const MAPPED: &str = r#"<Solution><Configurations><BuildType Name="Stealth" /><Platform Name="x64" /></Configurations><Project Path="Okapi/Okapi.csproj"><BuildType Project="Quagga" /></Project></Solution>"#;

/// Reads every state there is as `agent`, and returns each with its value.
///
/// # Errors
///
/// Returns that the agent is not answered.
fn everything_read_by(shell: &McpShell, agent: &Agent) -> Result<Vec<(String, String)>, Box<dyn Error>> {
    let listed = shell.ask(agent, AutomationRequest::ListStates)?;
    let AutomationResponse::States { states } = listed else { return Err(format!("unexpected answer: {listed:?}").into()) };
    let read = states.into_iter().map(|state| {
        let answer = shell.ask(agent, AutomationRequest::ReadState { state: state.id.clone(), start: None, count: None });
        (state.id, format!("{answer:?}"))
    });
    Ok(read.collect())
}

/// Covers BUILDCONFIG-024 and MCPOPTIONS-062: an agent with the permission Open Solutions that names a solution file outside its folders gets the same refusal
/// whether the file maps its project, is damaged or is not there. No state holds a name of it, and no language host hears of it.
#[test]
fn open_project_solution_when_an_agent_names_a_solution_outside_its_folders_should_tell_it_nothing_of_the_file() {
    let mut outcomes = Vec::new();
    for (case, text) in [("it maps its project", Some(MAPPED)), ("it is damaged", Some("<Solution><Stealth")), ("it is missing", None)] {
        // Arrange
        let files = SolutionOnDisk::new();
        drop(files.load());
        let path = files.path(OUTSIDE);
        files.write("Outside/Okapi/Okapi.csproj", "<Project />");
        if let Some(content) = text {
            fs::write(&path, content).expect("the solution file can be written");
        }
        let shell = McpShell::remembering(&settings_with(&["Open Solutions"]), files.key_folder()).expect("the app starts");
        let language_host = FakeLanguageHost::default();
        shell.context.update(|app| LanguageHost::set(app, language_host.client()));
        let agent = shell.attach_with(vec![files.path("Shop")]).expect("the agent can attach");

        // Act
        let outcome = shell.run_as(&agent, "file.open-project-solution", &[("path", &path.to_string_lossy())]);
        shell.settle();

        // Assert
        assert!(matches!(&outcome, Some(RunOutcome::Failed { message }) if !message.contains("Zebra")), "{case}: {outcome:?}");
        let told = everything_read_by(&shell, &agent).expect("the agent is answered");
        let leaks: Vec<_> = told.iter().filter(|(_, value)| SECRETS.iter().any(|secret| value.contains(secret))).collect();
        assert!(leaks.is_empty(), "{case}: {leaks:#?}");
        assert!(language_host.try_next_start().is_none(), "{case}: a language host was started");
        outcomes.push(outcome);
    }
    assert!(outcomes.windows(2).all(|pair| pair[0] == pair[1]), "{outcomes:?}");
}
