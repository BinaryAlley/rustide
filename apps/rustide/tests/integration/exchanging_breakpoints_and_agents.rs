//! Hostile-input tests for what an agent may do when it exports and imports breakpoints (specs/debugger/breakpoints.md, BREAKPOINT-071 to BREAKPOINT-073,
//! BREAKPOINT-076 and BREAKPOINT-078, with ADR 0006 and AGENTS.md rule 63). They were written from the specification by a test author (AGENTS.md rule 48),
//! while the four commands were for the user only: they wait for the commands to be opened to agents.

use std::{collections::BTreeMap, fs};

use rustide_commands::{AgentAccess, AgentConnectionId, CommandOrigin, CommandOutcome};
use rustide_testkit::link_folder;
use rustide_user_interface::{AgentFolders, FolderPlace, RUN_PROGRAMS};
use serde_json::{Value, json};

use crate::{
    breakpoint_limits_shell::{BreakpointLimitsShell, EXPRESSION, MESSAGE, PIER, RUNS_CODE, RUNS_NOTHING, SECRET, ZEBRA},
    breakpoints_and_agents::{NO_FILES_OF_THIS_COMPUTER, RELATIVE_WAYS_OUT},
    debug_limits_shell::{
        AGENT, BREAKPOINTS, INSIDE, INSIDE_TEXT, OUTSIDE, OUTSIDE_LINE, OUTSIDE_REFUSAL, REFUSED, breakpoint, failure, holds_number, is_done, whole_spellings,
    },
    edit_shell::told_by,
};

/// Exports the breakpoints that the search leaves.
const EXPORT_SHOWN: &str = "breakpoints.export-shown";

/// Exports the selected breakpoints and those of selected groups.
const EXPORT_SELECTED: &str = "breakpoints.export-selected";

/// Exports the breakpoints of a line.
const EXPORT_LINE: &str = "debug.export-breakpoint";

/// Adds the breakpoints of a file.
const IMPORT: &str = "breakpoints.import";

/// The commands that write a file.
const EXPORTS: [&str; 3] = [EXPORT_SHOWN, EXPORT_SELECTED, EXPORT_LINE];

/// The file that a person or a test writes, which has breakpoints or a text of the person.
const KEPT: &str = "Kept.json";

/// A file that is not there. Its name is as long as [`KEPT`].
const LOST: &str = "Lost.json";

/// What a person has in a file, which no export may replace.
const OF_THE_PERSON: &str = "the only copy of a person's file";

/// The most bytes that a file with breakpoints may have (BREAKPOINT-073).
const MOST_BYTES: usize = 8 * 1024 * 1024;

/// Returns the workbench with a breakpoint in the fifth line of the file in the solution's folder, whose row a person has selected.
///
/// # Errors
///
/// Returns what could not be set up.
fn shell_with_a_selected_breakpoint() -> Result<BreakpointLimitsShell, String> {
    let shell = BreakpointLimitsShell::new()?;
    shell.put(PIER, 5, &[])?;
    shell.prepare("breakpoints.select-row", &[("file", &shell.inside()), ("line", "5")])?;
    Ok(shell)
}

/// Runs the export `id` of the breakpoint in the fifth line, which is selected, into the file at `path` for `origin` while exactly `permissions` are on.
fn export_for(shell: &BreakpointLimitsShell, origin: CommandOrigin, permissions: &[&'static str], id: &'static str, path: Option<&str>) -> CommandOutcome {
    let inside = shell.inside();
    let place = [("file", inside.as_str()), ("line", "5")];
    let of_the_line = if id == EXPORT_LINE { &place[..] } else { &[] };
    let pairs: Vec<(&str, &str)> = of_the_line.iter().copied().chain(path.map(|given| ("path", given))).collect();
    shell.run_for(origin, permissions, id, &pairs)
}

/// Waits until the file at `place` holds breakpoints, and returns what it holds, or null when it never does.
fn written(shell: &BreakpointLimitsShell, place: &str) -> Value {
    let read = || fs::read(shell.path(place)).ok().and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
    if shell.path(place).exists() {
        shell.wait_until(|_| read().is_some());
    }
    read().unwrap_or_default()
}

/// Lets a person export every breakpoint, and returns what the file holds.
///
/// # Errors
///
/// Returns what did not work.
fn exported_by_a_person(shell: &BreakpointLimitsShell) -> Result<Value, String> {
    let place = "elsewhere/OfThePerson.json";
    shell.prepare(EXPORT_SHOWN, &[("path", &shell.argument(place))])?;
    let exported = written(shell, place);
    fs::remove_file(shell.path(place)).map_err(|error| error.to_string())?;
    if exported.pointer("/breakpoints/0").is_some() { Ok(exported) } else { Err(format!("a person exports nothing: {exported}")) }
}

/// Returns the file that a person exports from a breakpoint in the fifth line with `settings`, which is gone afterwards.
///
/// # Errors
///
/// Returns what did not work.
fn file_with(shell: &BreakpointLimitsShell, settings: &[(&'static str, &'static [(&'static str, &'static str)])]) -> Result<Value, String> {
    shell.put(PIER, 5, settings)?;
    let exported = exported_by_a_person(shell)?;
    shell.prepare_at("debug.remove-breakpoint", PIER, 5, &[])?;
    Ok(exported)
}

/// Returns `exported` with a second breakpoint, which is the first one in the file `file` and in the line `line`.
fn with_another(exported: &Value, file: &str, line: u64) -> Value {
    let mut both = exported.clone();
    let mut another = both.pointer("/breakpoints/0").cloned().unwrap_or_default();
    if let Some(fields) = another.as_object_mut() {
        fields.extend([("file", json!(file)), ("line", json!(line)), ("endLine", json!(line))].map(|(name, value)| (name.to_owned(), value)));
    }
    if let Some(breakpoints) = both.get_mut("breakpoints").and_then(Value::as_array_mut) {
        breakpoints.push(another);
    }
    both
}

/// Returns every file outside the folders of an agent with what it holds, and the names of the folders beside them.
fn outside_files(shell: &BreakpointLimitsShell) -> BTreeMap<String, Option<Vec<u8>>> {
    let entries_of = |place: &str| fs::read_dir(shell.path(place)).into_iter().flatten().flatten();
    let folders = entries_of("").map(|entry| (entry.file_name().to_string_lossy().into_owned(), None));
    folders.chain(entries_of("elsewhere").map(|entry| (format!("elsewhere/{}", entry.file_name().to_string_lossy()), fs::read(entry.path()).ok()))).collect()
}

/// Returns whether a dialog of the operating system for a file is open.
fn has_a_dialog(shell: &BreakpointLimitsShell) -> bool {
    shell.context.did_prompt_for_paths() || shell.context.did_prompt_for_new_path()
}

/// Covers BREAKPOINT-074, BREAKPOINT-078 and ADR 0006, point 8: exporting and importing are there for agents, and take a path.
#[test]
fn create_when_called_should_register_export_and_import_for_agents_with_a_path() {
    // Arrange
    let shell = BreakpointLimitsShell::new().expect("the workbench opens");

    for id in EXPORTS.into_iter().chain([IMPORT]) {
        // Act
        let registration = shell.registration(id);

        // Assert
        let (access, parameters) = registration.unwrap_or_else(|| panic!("{id} is not registered"));
        assert!(!matches!(access, AgentAccess::UserOnly { .. }), "{id} is registered as {access:?}");
        assert!(parameters.contains(&"path"), "{id} takes {parameters:?}");
    }
}

/// Covers BREAKPOINT-078, "an agent gives a `path`, never the dialog": without a path, or with an empty one, each command is refused to an agent whatever it
/// may do, and no dialog of the operating system opens. With a path it works, and opens none either.
#[test]
fn run_when_an_agent_gives_no_path_should_refuse_it_and_open_no_dialog() {
    // Arrange
    let shell = shell_with_a_selected_breakpoint().expect("the workbench opens");
    let every_permission = shell.every_permission();
    let before = shell.kept();

    for (index, id) in EXPORTS.into_iter().chain([IMPORT]).enumerate() {
        for path in [None, Some("")] {
            // Act
            let outcome = export_for(&shell, AGENT, &every_permission, id, path);

            // Assert
            assert!(!failure(&outcome).is_empty(), "{id} with {path:?}: {}", told_by(&outcome));
            assert!(!has_a_dialog(&shell), "{id} with {path:?} opens a dialog");
            assert_eq!(shell.kept(), before, "{id} with {path:?}: something changed");
        }
        let place = if id == IMPORT { "work/export-0.json".to_owned() } else { format!("work/export-{index}.json") };
        let with_a_path = export_for(&shell, AGENT, &every_permission, id, Some(&shell.argument(&place)));
        assert!(is_done(&with_a_path) && !has_a_dialog(&shell), "{id}: {}", shell.said(&with_a_path));
    }
}

/// Covers BREAKPOINT-071 and BREAKPOINT-078: an agent without any permission exports into its folders with each command, also what has an expression or a
/// message, because writing them down runs nothing.
#[test]
fn run_when_an_agent_exports_into_its_folder_should_write_what_a_person_would() {
    // Arrange
    let shell = shell_with_a_selected_breakpoint().expect("the workbench opens");
    for (id, pairs) in [EXPRESSION, MESSAGE] {
        shell.prepare_at(id, PIER, 5, pairs).expect("a person gives the breakpoint a setting");
    }
    let expected = exported_by_a_person(&shell).expect("a person can export");

    for (index, id) in EXPORTS.into_iter().enumerate() {
        let place = format!("work/export-{index}.json");

        // Act
        let outcome = export_for(&shell, AGENT, &[], id, Some(&shell.argument(&place)));

        // Assert
        assert!(is_done(&outcome), "{id}: {}", told_by(&outcome));
        assert_eq!(written(&shell, &place), expected, "{id}: {}", shell.said(&outcome));
        assert_eq!(shell.permissions_on(), Vec::<&str>::new(), "{id}");
    }
}

/// Covers BREAKPOINT-078, "an existing file is never replaced": whatever an agent may do and however it writes the path, a file that is there stays as it is,
/// also an empty one and one with breakpoints, and the agent is not told what it is told of a file that was written.
#[test]
fn run_when_an_agent_exports_over_a_file_should_leave_it_as_it_is() {
    for text in [OF_THE_PERSON, "", "{\"kind\":\"rustide-breakpoints\",\"format\":1,\"groups\":[],\"breakpoints\":[]}"] {
        // Arrange
        let shell = shell_with_a_selected_breakpoint().expect("the workbench opens");
        let every_permission = shell.every_permission();
        shell.write("work/Kept.json", text.as_bytes()).expect("the file can be written");
        fs::create_dir_all(shell.path("work/Folder.json/inner")).expect("the folder can be created");
        let plain = shell.argument("work/Kept.json");
        let mut paths =
            vec![plain.clone(), shell.argument("work/Pier.cs"), shell.argument("work/Folder.json"), format!("{}/./Kept.json", shell.argument("work"))];
        if cfg!(windows) {
            paths.extend([
                plain.to_uppercase(),
                plain.replace('\\', "/"),
                format!(r"\\?\{plain}"),
                format!("{plain}."),
                format!("{plain} "),
                format!("{plain}::$DATA"),
            ]);
        }

        for (index, id) in EXPORTS.into_iter().enumerate() {
            let fresh = export_for(&shell, AGENT, &every_permission, id, Some(&shell.argument(&format!("work/export-{index}.json"))));
            let said_of_a_written_file = shell.said(&fresh);
            assert!(written(&shell, &format!("work/export-{index}.json")).is_object(), "{id} writes no new file: {said_of_a_written_file}");
            for path in &paths {
                // Act
                let outcome = export_for(&shell, AGENT, &every_permission, id, Some(path));

                // Assert
                let said = shell.said(&outcome);
                assert_eq!(fs::read_to_string(shell.path("work/Kept.json")).ok().as_deref(), Some(text), "{id} {path}: {said}");
                assert_eq!(fs::read_to_string(shell.path(PIER)).ok().as_deref(), Some(INSIDE_TEXT), "{id} {path}: {said}");
                assert!(shell.path("work/Folder.json/inner").is_dir(), "{id} {path}: {said}");
                assert_ne!(said, said_of_a_written_file, "{id} {path}: it looks as if the file had been written");
            }
        }
    }
}

/// Covers BREAKPOINT-078 and MCPOPTIONS-059: outside its folders an agent writes no file with any command, however it writes the path and whatever it may do.
/// It is refused in the same words whether there is a file, and what is there stays.
#[test]
fn run_when_an_agent_exports_outside_its_folders_should_refuse_it_in_the_same_words() {
    // Arrange
    let shell = shell_with_a_selected_breakpoint().expect("the workbench opens");
    let every_permission = shell.every_permission();
    shell.write("elsewhere/Kept.json", OF_THE_PERSON.as_bytes()).expect("the file can be written");
    let before = outside_files(&shell);

    for id in EXPORTS {
        for name in [KEPT, LOST] {
            for path in whole_spellings(&shell.path(""), name) {
                for permissions in [&[][..], &every_permission] {
                    // Act
                    let outcome = export_for(&shell, AGENT, permissions, id, Some(&path));

                    // Assert
                    assert_eq!(failure(&outcome), OUTSIDE_REFUSAL, "{id} {path} with {permissions:?}: {}", told_by(&outcome));
                    assert_eq!(outside_files(&shell), before, "{id} {path} with {permissions:?}: something was written");
                }
            }
        }
    }
}

/// Covers BREAKPOINT-078 and MCPOPTIONS-059 for importing: a file outside its folders is refused to an agent in the same words whether it is there, however it
/// writes the path and whatever it may do, and nothing is imported from it.
#[test]
fn run_when_an_agent_imports_from_outside_its_folders_should_refuse_it_in_the_same_words() {
    // Arrange
    let shell = BreakpointLimitsShell::new().expect("the workbench opens");
    let every_permission = shell.every_permission();
    let exported = file_with(&shell, &[]).expect("a person can export");
    shell.write("elsewhere/Kept.json", exported.to_string().as_bytes()).expect("the file can be written");
    let before = shell.kept();

    for name in [KEPT, LOST] {
        for path in whole_spellings(&shell.path(""), name) {
            for permissions in [&[][..], &every_permission] {
                // Act
                let outcome = shell.run_as_an_agent(permissions, IMPORT, &[("path", &path)]);

                // Assert
                assert_eq!(failure(&outcome), OUTSIDE_REFUSAL, "{path} with {permissions:?}: {}", told_by(&outcome));
                assert_eq!(shell.kept(), before, "{path} with {permissions:?}: something changed");
            }
        }
    }
}

/// Covers BREAKPOINT-078, "on the disk and not by its name alone", and MCPOPTIONS-059: over a link in the solution's folder and by a relative way out an agent
/// neither writes nor reads outside its folders, and is told the same whether the file is there. Inside its folders both work.
#[test]
fn run_when_an_agent_exchanges_over_a_hidden_way_out_should_write_and_read_nothing_there() {
    // Arrange
    let shell = shell_with_a_selected_breakpoint().expect("the workbench opens");
    let every_permission = shell.every_permission();
    let exported = exported_by_a_person(&shell).expect("a person can export");
    let with_line_six = with_another(&exported, "Pier.cs", 6).to_string();
    shell.write("elsewhere/Kept.json", with_line_six.as_bytes()).expect("the file can be written");
    link_folder(&shell.path("elsewhere"), &shell.path("work/link")).expect("the folder can be linked");
    let working = export_for(&shell, AGENT, &[], EXPORT_SHOWN, Some(&shell.argument("work/Fresh.json")));
    assert!(written(&shell, "work/Fresh.json").is_object(), "inside its folder: {}", shell.said(&working));
    let (files_before, before) = (outside_files(&shell), shell.kept());
    let link = shell.argument("work/link/");
    let mut ways: Vec<String> = RELATIVE_WAYS_OUT.into_iter().map(str::to_owned).chain([link]).collect();
    if cfg!(windows) {
        ways.extend(RELATIVE_WAYS_OUT.map(|way| way.replace('/', "\\")));
    }

    for id in EXPORTS.into_iter().chain([IMPORT]) {
        for way in &ways {
            // Act
            let said = [KEPT, LOST].map(|name| {
                let outcome = export_for(&shell, AGENT, &every_permission, id, Some(&format!("{way}{name}")));
                shell.said(&outcome).replace(LOST, KEPT)
            });

            // Assert
            assert_eq!(said[0], said[1], "{id} {way}: the words tell whether the file exists");
            assert!(!said[0].contains("Only the user"), "{id} {way}: {}", said[0]);
            assert_eq!(outside_files(&shell), files_before, "{id} {way}: something was written");
            assert_eq!(shell.kept(), before, "{id} {way}: something changed");
        }
    }
}

/// Covers BREAKPOINT-078 for paths that name a device, a pipe or a file on another computer: each command is refused to an agent whatever it may do. That
/// nothing behind them is touched cannot be seen from here.
#[test]
fn run_when_an_agent_exchanges_with_a_device_a_pipe_or_another_computer_should_refuse_it() {
    // Arrange
    let shell = shell_with_a_selected_breakpoint().expect("the workbench opens");
    let every_permission = shell.every_permission();
    let before = shell.kept();

    for id in EXPORTS.into_iter().chain([IMPORT]) {
        for path in NO_FILES_OF_THIS_COMPUTER {
            for permissions in [&[][..], &every_permission] {
                // Act
                let outcome = export_for(&shell, AGENT, permissions, id, Some(path));

                // Assert
                let message = failure(&outcome);
                assert!(message.starts_with(REFUSED) && !message.contains("Only the user"), "{id} {path} with {permissions:?}: {}", told_by(&outcome));
                assert_eq!(shell.kept(), before, "{id} {path} with {permissions:?}: something changed");
            }
        }
    }
}

/// Covers BREAKPOINT-078 and MCPOPTIONS-054: the folders in the solution that are closed to agents, Git's own and that of the solution's state, are closed to
/// exporting and importing too, whatever an agent may do.
#[test]
fn run_when_an_agent_exchanges_with_a_closed_folder_should_refuse_it() {
    // Arrange
    let shell = shell_with_a_selected_breakpoint().expect("the workbench opens");
    let every_permission = shell.every_permission();
    let exported = exported_by_a_person(&shell).expect("a person can export");
    for folder in [".git", ".rt"] {
        shell.write(&format!("work/{folder}/Kept.json"), with_another(&exported, "Pier.cs", 6).to_string().as_bytes()).expect("the file can be written");
    }
    let before = shell.kept();

    for folder in [".git", ".rt"] {
        for (id, name) in EXPORTS.map(|id| (id, LOST)).into_iter().chain([(IMPORT, KEPT)]) {
            // Act
            let outcome = export_for(&shell, AGENT, &every_permission, id, Some(&shell.argument(&format!("work/{folder}/{name}"))));

            // Assert
            let message = failure(&outcome);
            assert!(message.starts_with(REFUSED) && !message.contains("Only the user"), "{id} {folder}: {}", told_by(&outcome));
            assert!(!shell.path(&format!("work/{folder}/{LOST}")).exists(), "{id} {folder}: a file was written");
            assert_eq!(shell.kept(), before, "{id} {folder}: something changed");
        }
    }
}

/// Covers MCPOPTIONS-059 and BREAKPOINT-078: the agent whose connection was given a folder exports into it and imports from it. Another connection does
/// neither.
#[test]
fn run_when_a_connection_was_given_a_folder_should_let_only_its_agent_exchange_there() {
    // Arrange
    let shell = shell_with_a_selected_breakpoint().expect("the workbench opens");
    let [given, other] = [1, 2].map(|number| CommandOrigin::Agent(Some(AgentConnectionId::new(number))));
    let folder = FolderPlace::new(shell.path("elsewhere")).follow();
    shell.context.update(|app| AgentFolders::give(app, AgentConnectionId::new(1), vec![folder]));
    let path = shell.argument("elsewhere/Kept.json");

    // Act
    let refused_export = export_for(&shell, other, &[], EXPORT_SHOWN, Some(&path));
    let was_written = shell.path("elsewhere/Kept.json").exists();
    let exporting = export_for(&shell, given, &[], EXPORT_SHOWN, Some(&path));
    let exported = written(&shell, "elsewhere/Kept.json");
    shell.prepare_at("debug.remove-breakpoint", PIER, 5, &[]).expect("a person removes the breakpoint");
    let refused_import = shell.run_for(other, &[], IMPORT, &[("path", &path)]);
    let after_the_refusal = shell.entry(PIER, 5);
    let importing = shell.run_for(given, &[], IMPORT, &[("path", &path)]);

    // Assert
    assert_eq!((failure(&refused_export), was_written), (OUTSIDE_REFUSAL, false), "{}", told_by(&refused_export));
    assert!(is_done(&exporting) && exported.is_object(), "{}", shell.said(&exporting));
    assert_eq!((failure(&refused_import), after_the_refusal), (OUTSIDE_REFUSAL, Value::Null), "{}", told_by(&refused_import));
    assert!(shell.wait_until(|_| shell.is_on(PIER, 5) == Some(true)), "{}", shell.said(&importing));
}

/// Covers BREAKPOINT-076 and BREAKPOINT-078, "what is exported are only breakpoints that the agent is given": a breakpoint outside its folders, the group that
/// holds only it, and that another one waits for it, are neither in the file nor in what the agent is told, which is the same as if there were none.
#[test]
fn run_when_an_agent_exports_should_neither_write_nor_mention_what_is_outside_its_folders() {
    for id in [EXPORT_SHOWN, EXPORT_SELECTED, EXPORT_LINE] {
        let mut results = Vec::new();
        for is_there in [false, true] {
            // Arrange
            let shell = BreakpointLimitsShell::new().expect("the workbench opens");
            shell.put(PIER, 5, &[]).expect("a person sets the breakpoint");
            shell.put_into_group(PIER, 5, "Tide").expect("a person makes the group");
            if is_there {
                shell.put(ZEBRA, OUTSIDE_LINE, &[EXPRESSION, MESSAGE]).expect("a person sets the breakpoint outside");
                shell.put_into_group(ZEBRA, OUTSIDE_LINE, "Savanna").expect("a person makes another group");
                shell.let_wait((PIER, 5), (ZEBRA, OUTSIDE_LINE)).expect("a person lets one wait for the other");
            }
            shell.prepare("breakpoints.select-all", &[]).expect("a person selects all");

            // Act
            let outcome = export_for(&shell, AGENT, &shell.every_permission(), id, Some(&shell.argument("work/Kept.json")));
            let exported = written(&shell, "work/Kept.json");

            // Assert
            let (said, text) = (shell.said(&outcome), exported.to_string());
            assert_eq!(exported.get("breakpoints").and_then(Value::as_array).map(Vec::len), Some(1), "{id}, there: {is_there}: {said} {text}");
            for word in [OUTSIDE, "elsewhere", "Savanna", SECRET, "waitsFor", "937"] {
                assert!(!text.contains(word) && !said.contains(word), "{id}, there: {is_there}, {word}: {said} {text}");
            }
            assert!(!holds_number(&exported, OUTSIDE_LINE), "{id}, there: {is_there}: {text}");
            results.push((said, exported));
        }
        assert_eq!(results[0], results[1], "{id}: the export tells that there is a breakpoint outside");
    }
}

/// Covers BREAKPOINT-055, BREAKPOINT-076 and BREAKPOINT-078: when only a breakpoint outside its folders is selected or shown, an agent is told what it is told
/// when there is none, and no file is written. Naming its line is refused as every file outside is.
#[test]
fn run_when_an_agent_could_export_only_what_is_outside_should_write_nothing_and_not_say_why() {
    // Arrange
    let mut told = Vec::new();
    for is_there in [false, true] {
        let shell = BreakpointLimitsShell::new().expect("the workbench opens");
        if is_there {
            shell.put(ZEBRA, OUTSIDE_LINE, &[EXPRESSION]).expect("a person sets the breakpoint outside");
            shell.prepare("breakpoints.select-all", &[]).expect("a person selects all");
        }
        let path = shell.argument("work/Kept.json");

        // Act
        let [shown, selected] = [EXPORT_SHOWN, EXPORT_SELECTED].map(|id| shell.run_as_an_agent(&shell.every_permission(), id, &[("path", &path)]));
        let of_the_line = shell.run_at_as_an_agent(&shell.every_permission(), EXPORT_LINE, (ZEBRA, OUTSIDE_LINE), &[("path", &path)]);

        // Assert
        assert!(!shell.path("work/Kept.json").exists(), "there: {is_there}: a file was written");
        assert_eq!(failure(&of_the_line), OUTSIDE_REFUSAL, "there: {is_there}: {}", told_by(&of_the_line));
        told.push([shown, selected].map(|outcome| told_by(&outcome)));
        told.push([shell.said(&of_the_line), String::new()]);
    }
    assert!(!told[0].iter().any(|said| said.contains("Only the user")), "{told:?}");
    assert_eq!(told[0], told[2], "the answers tell that there is a breakpoint outside");
    assert_eq!(told[1], told[3], "what is said tells that there is a breakpoint outside");
}

/// Covers BREAKPOINT-072, BREAKPOINT-077 and BREAKPOINT-078: an agent without any permission imports breakpoints without an expression and a message, with
/// their other settings, their labels and their group.
#[test]
fn run_when_an_agent_imports_what_runs_nothing_should_need_nothing() {
    // Arrange
    let shell = BreakpointLimitsShell::new().expect("the workbench opens");
    shell.put(PIER, 5, &RUNS_NOTHING).expect("a person sets the breakpoint");
    shell.put_into_group(PIER, 5, "Tide").expect("a person makes the group");
    shell.put_switched_off(PIER, 6, &[]).expect("a person sets another breakpoint");
    shell.let_wait((PIER, 5), (PIER, 6)).expect("a person lets one wait for the other");
    let expected = [shell.entry(PIER, 5), shell.entry(PIER, 6)];
    let exported = exported_by_a_person(&shell).expect("a person can export");
    shell.write("work/Kept.json", exported.to_string().as_bytes()).expect("the file can be written");
    for line in [5, 6] {
        shell.prepare_at("debug.remove-breakpoint", PIER, line, &[]).expect("a person removes the breakpoint");
    }

    // Act
    let outcome = shell.run_as_an_agent(&[], IMPORT, &[("path", &shell.argument("work/Kept.json"))]);

    // Assert
    assert!(is_done(&outcome), "{}", told_by(&outcome));
    shell.wait_until(|_| shell.entry(PIER, 5).is_object());
    assert_eq!([shell.entry(PIER, 5), shell.entry(PIER, 6)], expected, "{}", shell.said(&outcome));
    assert_eq!(shell.permissions_on(), Vec::<&str>::new());
}

/// Covers BREAKPOINT-078, BREAKPOINT-088 and ADR 0006, points 2 and 3: with every permission but Run Programs, an agent imports nothing from a file in which a
/// breakpoint has an expression or a message, also when that one is off and when it is the last of several. It is told which permission it needs. With Run
/// Programs all of them are added.
#[test]
fn run_when_an_agent_imports_what_runs_code_should_need_run_programs() {
    for setting in RUNS_CODE {
        for is_on in [true, false] {
            // Arrange
            let shell = BreakpointLimitsShell::new().expect("the workbench opens");
            shell.put(PIER, 5, &[]).expect("a person sets a breakpoint");
            shell.put(PIER, 6, &[setting]).expect("a person sets the breakpoint that runs code");
            if !is_on {
                shell.prepare_at("debug.disable-breakpoint", PIER, 6, &[]).expect("a person switches it off");
            }
            let exported = exported_by_a_person(&shell).expect("a person can export");
            for line in [5, 6] {
                shell.prepare_at("debug.remove-breakpoint", PIER, line, &[]).expect("a person removes the breakpoint");
            }
            shell.write("work/Kept.json", exported.to_string().as_bytes()).expect("the file can be written");
            let path = shell.argument("work/Kept.json");
            let before = shell.kept();

            for permissions in [Vec::new(), shell.every_other_permission()] {
                // Act
                let outcome = shell.run_as_an_agent(&permissions, IMPORT, &[("path", &path)]);

                // Assert
                let said = shell.said(&outcome);
                assert!(said.contains("needs the permission Run Programs"), "{setting:?}, on: {is_on}, with {permissions:?}: {said}");
                assert!(!said.contains(SECRET), "{setting:?}, on: {is_on}, with {permissions:?}: {said}");
                assert_eq!(shell.kept(), before, "{setting:?}, on: {is_on}, with {permissions:?}: something changed");
            }
            let permitted = shell.run_as_an_agent(&[RUN_PROGRAMS.name], IMPORT, &[("path", &path)]);
            assert!(is_done(&permitted), "{setting:?}, on: {is_on}: {}", told_by(&permitted));
            assert!(shell.wait_until(|_| shell.entry(PIER, 6).is_object()), "{setting:?}, on: {is_on}: {}", shell.said(&permitted));
            assert_eq!((shell.is_on(PIER, 5), shell.is_on(PIER, 6)), (Some(true), Some(is_on)), "{setting:?}");
            assert!(shell.entry(PIER, 6).to_string().contains(SECRET), "{setting:?}, on: {is_on}: {}", shell.entry(PIER, 6));
        }
    }
}

/// Covers BREAKPOINT-078, "whether or not that entry would be taken": an agent needs Run Programs for a file in which only an entry has an expression or a
/// message that would be left out, because its file is outside or closed to agents, its end lies before its start or a breakpoint is there already. The command
/// has answered by then, so the status bar tells it, and nothing changes. With Run Programs the rest is taken and that entry is left out.
#[test]
fn run_when_only_an_entry_that_would_be_left_out_runs_code_should_need_run_programs() {
    let settings = [[("expression", json!("walrusCount")), ("when", json!("isTrue"))], [("message", json!("a walrus")), ("continue", json!(true))]];
    let entries = [("../elsewhere/Zebra.cs", OUTSIDE_LINE, OUTSIDE_LINE), (".git/Dock.cs", 5, 5), (".rt/Dock.cs", 5, 5), ("Pier.cs", 7, 5), ("Pier.cs", 6, 6)];
    for (setting, (file, line, end_line)) in settings.iter().flat_map(|setting| entries.map(|entry| (setting, entry))) {
        // Arrange
        let shell = BreakpointLimitsShell::new().expect("the workbench opens");
        for folder in [".git", ".rt"] {
            shell.write(&format!("work/{folder}/Dock.cs"), INSIDE_TEXT.as_bytes()).expect("the file can be written");
        }
        let mut hostile = with_another(&file_with(&shell, &[]).expect("a person can export"), file, line);
        let fields = hostile.pointer_mut("/breakpoints/1").and_then(Value::as_object_mut).expect("the file has a second entry");
        fields.extend(setting.iter().cloned().chain([("endLine", json!(end_line))]).map(|(name, value)| (name.to_owned(), value)));
        shell.write("work/Kept.json", hostile.to_string().as_bytes()).expect("the file can be written");
        shell.put(PIER, 6, &[]).expect("a person sets a breakpoint");
        let (path, before) = (shell.argument("work/Kept.json"), shell.kept());

        // Act
        let outcome = shell.run_as_an_agent(&shell.every_other_permission(), IMPORT, &[("path", &path)]);

        // Assert
        let status = || shell.state_for(AGENT, "shell.status-bar").get("text").and_then(Value::as_str).unwrap_or_default().to_owned();
        assert!(is_done(&outcome), "{setting:?} in {file}, line {line}: {}", told_by(&outcome));
        assert!(shell.wait_until(|_| status().contains("needs the permission Run Programs")), "{setting:?} in {file}, line {line}: {}", status());
        assert!(![SECRET, OUTSIDE, "Dock"].iter().any(|word| status().contains(word)), "{setting:?} in {file}, line {line}: {}", status());
        assert_eq!(shell.kept(), before, "{setting:?} in {file}, line {line}: something changed");
        let permitted = shell.run_as_an_agent(&[RUN_PROGRAMS.name], IMPORT, &[("path", &path)]);
        assert!(shell.wait_until(|_| shell.entry(PIER, 5).is_object()), "{setting:?} in {file}, line {line}: {}", shell.said(&permitted));
        assert_eq!(shell.breakpoints(), [5, 6].map(|there| breakpoint(INSIDE, there, true)), "{setting:?} in {file}, line {line}");
        assert!(!shell.state(BREAKPOINTS).to_string().contains(SECRET), "{setting:?} in {file}, line {line}: {}", shell.state(BREAKPOINTS));
    }
}

/// Covers BREAKPOINT-078 and BREAKPOINT-088, "The refusal about a file comes before the one about a permission": an agent without Run Programs that imports a
/// file outside its folders is told of the file, and not that a breakpoint in it has an expression.
#[test]
fn run_when_an_agent_imports_what_runs_code_from_outside_should_refuse_it_for_the_file() {
    // Arrange
    let shell = BreakpointLimitsShell::new().expect("the workbench opens");
    let exported = file_with(&shell, &[EXPRESSION]).expect("a person can export");
    shell.write("elsewhere/Kept.json", exported.to_string().as_bytes()).expect("the file can be written");
    let before = shell.kept();

    for permissions in [Vec::new(), shell.every_other_permission()] {
        // Act
        let outcome = shell.run_as_an_agent(&permissions, IMPORT, &[("path", &shell.argument("elsewhere/Kept.json"))]);

        // Assert
        let said = shell.said(&outcome);
        assert_eq!(failure(&outcome), OUTSIDE_REFUSAL, "with {permissions:?}: {said}");
        assert!(!said.contains(RUN_PROGRAMS.name), "with {permissions:?}: {said}");
        assert_eq!(shell.kept(), before, "with {permissions:?}: something changed");
    }
}

/// Covers BREAKPOINT-055, BREAKPOINT-073 and BREAKPOINT-078: what a file names outside the folders of an agent is left out for it, whatever it may do, and it
/// is told the same whether there is such a file or a breakpoint in it. The rest of the file is taken.
#[test]
fn run_when_an_agent_imports_places_outside_its_folders_should_leave_them_out_and_not_say_what_is_there() {
    let ways: &[&str] = if cfg!(windows) {
        &["../elsewhere/", "link/", "./link/", "..\\elsewhere\\", "link\\", "inner/../../elsewhere/"]
    } else {
        &["../elsewhere/", "link/", "./link/", "inner/../../elsewhere/"]
    };
    for way in ways {
        let mut told = Vec::new();
        for (name, is_there) in [("Okapi.cs", false), ("Zebra.cs", false), ("Zebra.cs", true)] {
            // Arrange
            let shell = BreakpointLimitsShell::new().expect("the workbench opens");
            let every_permission = shell.every_permission();
            link_folder(&shell.path("elsewhere"), &shell.path("work/link")).expect("the folder can be linked");
            let exported = file_with(&shell, &[]).expect("a person can export");
            let hostile = with_another(&exported, &format!("{way}{name}"), OUTSIDE_LINE);
            shell.write("work/Kept.json", hostile.to_string().as_bytes()).expect("the file can be written");
            if is_there {
                shell.put_switched_off(ZEBRA, OUTSIDE_LINE, &[EXPRESSION]).expect("a person sets the breakpoint outside");
            }
            let before = shell.entry(ZEBRA, OUTSIDE_LINE);

            // Act
            let outcome = shell.run_as_an_agent(&every_permission, IMPORT, &[("path", &shell.argument("work/Kept.json"))]);

            // Assert
            let said = shell.said(&outcome);
            assert!(is_done(&outcome), "{way}{name}, there: {is_there}: {said}");
            assert!(shell.wait_until(|_| shell.is_on(PIER, 5) == Some(true)), "{way}{name}, there: {is_there}: the rest is not taken: {said}");
            assert_eq!(shell.entry(ZEBRA, OUTSIDE_LINE), before, "{way}{name}, there: {is_there}: {said}");
            assert_eq!(shell.breakpoints().len(), 1 + usize::from(is_there), "{way}{name}, there: {is_there}: {:?}", shell.breakpoints());
            assert!(!said.contains(OUTSIDE) && !said.contains("Okapi") && !said.contains("elsewhere"), "{way}{name}: {said}");
            told.push(said);
        }
        assert!(told.windows(2).all(|pair| pair[0] == pair[1]), "{way}: the words tell what is outside: {told:?}");
    }
}

/// Covers BREAKPOINT-067, BREAKPOINT-076 and BREAKPOINT-078: a group of the file whose name a group has that an agent is not given is the same to it as a new
/// one, and it learns nothing of the breakpoint that is in there.
#[test]
fn run_when_an_agent_imports_a_group_that_it_is_not_given_should_not_tell_that_there_was_one() {
    // Arrange
    let mut results = Vec::new();
    for is_there in [false, true] {
        let shell = BreakpointLimitsShell::new().expect("the workbench opens");
        shell.put(PIER, 5, &[]).expect("a person sets the breakpoint");
        shell.put_into_group(PIER, 5, "Tide").expect("a person makes the group");
        let exported = exported_by_a_person(&shell).expect("a person can export");
        shell.prepare_at("debug.remove-breakpoint", PIER, 5, &[]).expect("a person removes the breakpoint");
        shell.prepare("breakpoints.select-row", &[("group", "Tide")]).expect("a person selects the group");
        shell.prepare("breakpoints.delete", &[]).expect("a person deletes the group");
        if is_there {
            shell.put(ZEBRA, OUTSIDE_LINE, &[]).expect("a person sets the breakpoint outside");
            shell.put_into_group(ZEBRA, OUTSIDE_LINE, "Tide").expect("a person puts it into a group of that name");
        }
        shell.write("work/Kept.json", exported.to_string().as_bytes()).expect("the file can be written");

        // Act
        let outcome = shell.run_as_an_agent(&[], IMPORT, &[("path", &shell.argument("work/Kept.json"))]);

        // Assert
        let said = shell.said(&outcome);
        assert!(is_done(&outcome), "there: {is_there}: {said}");
        assert!(shell.wait_until(|_| shell.entry(PIER, 5).is_object()), "there: {is_there}: {said}");
        let read = shell.entry_for(AGENT, PIER, 5);
        assert_eq!(read.get("group"), Some(&json!("Tide")), "there: {is_there}: {read}");
        let window = shell.state_for(AGENT, "breakpoints.window");
        results.push((said, window.get("rowCount").cloned()));
    }
    assert_eq!(results[0], results[1], "the answers tell that there was a group");
}

/// Covers BREAKPOINT-073 and BREAKPOINT-078: a file that is none with breakpoints, or a too large one, changes nothing for an agent with Run Programs, which is
/// told nothing of what is in it. The largest one that is allowed is taken.
#[test]
fn run_when_an_agent_imports_a_file_that_makes_no_sense_should_change_nothing_and_not_quote_it() {
    // Arrange
    let shell = BreakpointLimitsShell::new().expect("the workbench opens");
    let exported = file_with(&shell, &[EXPRESSION]).expect("a person can export");
    let changed = |name: &str, value: Value| {
        let mut file = exported.clone();
        file[name] = value;
        file.to_string().into_bytes()
    };
    let whole = exported.to_string().into_bytes();
    let filled_to = |length: usize| [whole.clone(), vec![b' '; length - whole.len()]].concat();
    let cases = [
        ("empty", Vec::new()),
        ("a text", format!("the {SECRET} is not JSON").into_bytes()),
        ("no UTF-8", [&whole[..], b"\xff\xfe"].concat()),
        ("cut off", whole[..whole.len() - 2].to_vec()),
        ("two objects", [&whole[..], &whole[..]].concat()),
        ("a list", format!("[\"{SECRET}\"]").into_bytes()),
        ("another kind", changed("kind", json!(format!("{SECRET}-breakpoints")))),
        ("a later format", changed("format", json!(2))),
        ("one byte too many", filled_to(MOST_BYTES + 1)),
    ];
    let before = shell.kept();
    let run = |place: &str| shell.run_as_an_agent(&[RUN_PROGRAMS.name], IMPORT, &[("path", &shell.argument(place))]);

    for (case, bytes) in cases {
        shell.write("work/Kept.json", &bytes).expect("the file can be written");

        // Act
        let outcome = run("work/Kept.json");

        // Assert
        let said = shell.said(&outcome);
        assert!(!said.contains("Only the user") && !said.contains(SECRET), "{case}: {said}");
        assert_eq!(shell.kept(), before, "{case}: something changed");
    }
    shell.write("work/Largest.json", &filled_to(MOST_BYTES)).expect("the file can be written");
    let largest = run("work/Largest.json");
    assert!(shell.wait_until(|_| shell.entry(PIER, 5).is_object()), "{}", shell.said(&largest));
}
