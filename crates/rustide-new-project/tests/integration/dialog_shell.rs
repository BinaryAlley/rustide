//! [`DialogShell`]: the shell with the dialog for new projects, whose kinds and projects come from hosts that the test plays
//! (specs/shell/new-project.md, NEWPROJ-001 to NEWPROJ-046).

use rustide_commands::CommandOutcome;
use rustide_host_protocol::{
    OfferedProjectKind, ProjectKindEdition, ProjectKindFramework, ProjectKindOption, ProjectKindOptionChoice, ProjectKindOptionType, ProjectKindOptionUse,
};
use serde_json::Value;

use crate::{
    creation_shell::{ADD_NEW, CreationShell, listed, started},
    new_project_shell::succeeded,
};

/// The state of the dialog.
pub(crate) const DIALOG: &str = "new-project.dialog";

/// Looks for a text in the kinds.
pub(crate) const SEARCH: &str = "new-project.search";

/// Sets one of the filters.
pub(crate) const SET_FILTER: &str = "new-project.set-filter";

/// Empties the search and sets all filters back.
pub(crate) const CLEAR_FILTERS: &str = "new-project.clear-filters";

/// Selects a kind.
pub(crate) const SELECT_KIND: &str = "new-project.select-kind";

/// Selects one of the kinds used last.
pub(crate) const SELECT_USED_KIND: &str = "new-project.select-used-kind";

/// Goes on from the first page to the second one.
pub(crate) const NEXT: &str = "new-project.next";

/// Goes back to the page before.
pub(crate) const BACK: &str = "new-project.back";

/// Names the project.
pub(crate) const SET_PROJECT_NAME: &str = "new-project.set-project-name";

/// Sets the location.
pub(crate) const SET_LOCATION: &str = "new-project.set-location";

/// Asks for the location with the dialog of the system.
pub(crate) const CHOOSE_LOCATION: &str = "new-project.choose-location";

/// Says whether the project goes to a new solution or to the open one.
pub(crate) const SET_SOLUTION: &str = "new-project.set-solution";

/// Names the solution.
pub(crate) const SET_SOLUTION_NAME: &str = "new-project.set-solution-name";

/// Sets the box that puts the solution and the project into the same directory.
pub(crate) const SET_SAME_DIRECTORY: &str = "new-project.set-same-directory";

/// Goes on from the second page to the options of the kind.
pub(crate) const CHOOSE_OPTIONS: &str = "new-project.choose-options";

/// Chooses the framework.
pub(crate) const SET_FRAMEWORK: &str = "new-project.set-framework";

/// Chooses the value of an option.
pub(crate) const SET_OPTION: &str = "new-project.set-option";

/// Creates the project.
pub(crate) const CREATE: &str = "new-project.create";

/// Closes the message about a failure.
pub(crate) const CLOSE_MESSAGE: &str = "new-project.close-message";

/// Closes the dialog.
pub(crate) const CLOSE: &str = "new-project.close-dialog";

/// The shell with what the dialog needs.
pub(crate) struct DialogShell {
    /// The shell.
    pub(crate) creation: CreationShell,
}

impl DialogShell {
    /// Sets up the shell with the solution open.
    ///
    /// # Errors
    ///
    /// Returns why that was not possible.
    pub(crate) fn new() -> Result<Self, String> {
        Ok(Self { creation: CreationShell::new()? })
    }

    /// Sets up the shell with no solution open.
    ///
    /// # Errors
    ///
    /// Returns why that was not possible.
    pub(crate) fn with_nothing_open() -> Result<Self, String> {
        Ok(Self { creation: CreationShell::with_nothing_open()? })
    }

    /// Opens the dialog with the command `id` as a person does, and lets the SDK tell [`offered`].
    ///
    /// # Errors
    ///
    /// Returns what the command said, or that the kinds were not asked for.
    pub(crate) fn open(&self, id: &'static str) -> Result<(), String> {
        self.open_with(id, &[])
    }

    /// Opens the dialog as [`Self::open`] does, with the arguments `pairs`.
    ///
    /// # Errors
    ///
    /// Returns what the command said, or that the kinds were not asked for.
    pub(crate) fn open_with(&self, id: &'static str, pairs: &[(&str, &str)]) -> Result<(), String> {
        let outcome = self.run(id, pairs);
        if outcome != CommandOutcome::Completed {
            return Err(format!("the dialog did not open: {outcome:?}"));
        }
        self.tell(offered())
    }

    /// Lets the host that is asked for the kinds tell `kinds`.
    ///
    /// # Errors
    ///
    /// Returns that none was asked.
    pub(crate) fn tell(&self, kinds: Vec<OfferedProjectKind>) -> Result<(), String> {
        let (mut host, request) = self.creation.listing_host()?;
        host.send(&listed(request.request_id, kinds)).map_err(|error| error.to_string())?;
        if self.creation.wait_until(|| self.field("/isListing") == false) { Ok(()) } else { Err(format!("the kinds were not taken: {}", self.state())) }
    }

    /// Goes on from the first page to the second one, and waits until the disk has said what there is to say about it.
    ///
    /// # Errors
    ///
    /// Returns what the command said, or that the disk has not answered.
    pub(crate) fn go_to_place(&self) -> Result<(), String> {
        self.act(NEXT, &[])?;
        self.looked()
    }

    /// Goes on from the first page to the third one.
    ///
    /// # Errors
    ///
    /// Returns what a command said, or that the disk has not answered.
    pub(crate) fn go_to_options(&self) -> Result<(), String> {
        self.go_to_place()?;
        self.act(CHOOSE_OPTIONS, &[])
    }

    /// Waits until nobody is looking at the disk for the second page any more.
    ///
    /// # Errors
    ///
    /// Returns how the page is when that does not happen.
    pub(crate) fn looked(&self) -> Result<(), String> {
        if self.creation.wait_until(|| self.field("/place/isLooking") == false) { Ok(()) } else { Err(format!("the disk has not answered: {}", self.state())) }
    }

    /// Waits on the third page until nobody is looking at the disk for the place of the project any more, and it is right.
    ///
    /// # Errors
    ///
    /// Returns how the dialog is when that does not happen.
    pub(crate) fn looked_for_options(&self) -> Result<(), String> {
        let is_right = || self.field("/page") == "options" && self.field("/canGoOn") == true;
        if self.creation.wait_until(is_right) { Ok(()) } else { Err(format!("nothing can be created: {}", self.state())) }
    }

    /// Runs the command `id` with `pairs` for a person, and lets everything that needs no other thread come to its end.
    pub(crate) fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        self.creation.shell.run(id, pairs)
    }

    /// Runs the command `id` with `pairs` for a person.
    ///
    /// # Errors
    ///
    /// Returns what it said unless it did what it was asked to.
    pub(crate) fn act(&self, id: &'static str, pairs: &[(&str, &str)]) -> Result<(), String> {
        let outcome = self.run(id, pairs);
        if outcome == CommandOutcome::Completed { Ok(()) } else { started(&outcome) }
    }

    /// Returns the state of the dialog as a person reads it.
    pub(crate) fn state(&self) -> Value {
        self.creation.shell.state(DIALOG)
    }

    /// Returns what `pointer` names in the state of the dialog, or null.
    pub(crate) fn field(&self, pointer: &str) -> Value {
        self.state().pointer(pointer).cloned().unwrap_or_default()
    }

    /// Returns the kinds in the list, each as its short name and its language.
    pub(crate) fn shown(&self) -> Vec<String> {
        self.field("/kinds").as_array().map_or_else(Vec::new, |kinds| kinds.iter().map(name_of).collect())
    }

    /// Creates a project called `name` of `kind` in `language` in the open solution, for an agent when it `is_an_agents`, and waits for its end.
    ///
    /// # Errors
    ///
    /// Returns what did not work.
    pub(crate) fn use_kind(&self, is_an_agents: bool, (kind, language): (&str, &str), name: &str) -> Result<(), String> {
        self.creation.begin(is_an_agents, ADD_NEW, &[("kind", kind), ("language", language), ("name", name)])?;
        let (mut listing, request) = self.creation.listing_host()?;
        listing.send(&listed(request.request_id, offered())).map_err(|error| error.to_string())?;
        self.creation.asked_to_create()?.create();
        let ended = self.creation.ended();
        if ended.get("result") == Some(&succeeded()) { Ok(()) } else { Err(format!("the project was not created: {ended}")) }
    }

    /// Returns the kinds used last, each as [`Self::shown`] has them.
    pub(crate) fn used(&self) -> Vec<String> {
        self.field("/usedKinds").as_array().map_or_else(Vec::new, |kinds| kinds.iter().map(name_of).collect())
    }

    /// Returns the selected kind as [`Self::shown`] has them, or an empty text.
    pub(crate) fn selected(&self) -> String {
        name_of(&self.field("/selectedKind"))
    }
}

/// Returns the short name and the language that `kind` has as state.
fn name_of(kind: &Value) -> String {
    let word = |name: &str| kind.get(name).and_then(Value::as_str).unwrap_or_default();
    format!("{} {}", word("kind"), word("language")).trim().to_owned()
}

/// Returns the kinds that the SDK of these tests offers: a console program in two languages, a library, a program for Windows, and one of an unknown author
/// that is for no language and has nothing to choose.
pub(crate) fn offered() -> Vec<OfferedProjectKind> {
    let modern: &[(&str, &str)] = &[("net11.0", ".NET 11.0"), ("net10.0", ".NET 10.0")];
    let library: &[(&str, &str)] = &[("net11.0", ".NET 11.0"), ("net10.0", ".NET 10.0"), ("netstandard2.1", ".NET Standard 2.1")];
    let console = |language: &str| OfferedProjectKind {
        editions: vec![ProjectKindEdition { frameworks: frameworks(modern), options: console_options() }],
        ..kind(("console", "Console App"), Some(language), &["Common", "Console"], Some("ConsoleApp1"))
    };
    vec![
        console("C#"),
        console("F#"),
        OfferedProjectKind {
            editions: vec![ProjectKindEdition { frameworks: frameworks(library), options: Vec::new() }],
            ..kind(("classlib", "Class Library"), Some("C#"), &["Common", "Library"], Some("ClassLibrary1"))
        },
        OfferedProjectKind {
            editions: vec![ProjectKindEdition { frameworks: frameworks(modern), options: Vec::new() }],
            ..kind(("winforms", "Windows Forms App"), Some("C#"), &["Common", "WinForms"], Some("WinFormsApp1"))
        },
        OfferedProjectKind { description: Some("What its author\r\nsays.".to_owned()), ..kind(("river", "River Bed"), None, &["Water"], None) },
    ]
}

/// Returns a kind with the short name and the name in `names`, for `language`, with one edition that has nothing to choose.
fn kind(names: (&str, &str), language: Option<&str>, labels: &[&str], suggested_name: Option<&str>) -> OfferedProjectKind {
    OfferedProjectKind {
        group: format!("River.{}", names.0),
        language: language.map(str::to_owned),
        short_names: vec![names.0.to_owned()],
        name: names.1.to_owned(),
        description: Some("What the author of a usual kind says.".to_owned()),
        labels: labels.iter().map(|label| (*label).to_owned()).collect(),
        suggested_name: suggested_name.map(str::to_owned),
        editions: vec![ProjectKindEdition { frameworks: Vec::new(), options: Vec::new() }],
    }
}

/// Returns the frameworks `pairs` of values and names.
fn frameworks(pairs: &[(&str, &str)]) -> Vec<ProjectKindFramework> {
    pairs.iter().map(|(value, name)| ProjectKindFramework { value: (*value).to_owned(), name: (*name).to_owned() }).collect()
}

/// Returns the options of the console program: one of each type, one that depends on another, and those that the dialog leaves out.
fn console_options() -> Vec<ProjectKindOption> {
    let option = |name: &str, display_name: &str, option_type: ProjectKindOptionType, default_value: Option<&str>| ProjectKindOption {
        name: name.to_owned(),
        display_name: display_name.to_owned(),
        description: Some(format!("What {name} does.")),
        option_type,
        default_value: default_value.map(str::to_owned),
        is_required: false,
        usable_with: None,
    };
    let choice = |value: &str, name: &str| ProjectKindOptionChoice { value: value.to_owned(), display_name: name.to_owned(), description: None };
    let depths = ProjectKindOptionType::Choice { choices: vec![choice("low", "Low"), choice("high", "High")] };
    let combinations = vec![vec!["true".to_owned()]];
    vec![
        option("warm", "Warm water", ProjectKindOptionType::YesNo, Some("false")),
        ProjectKindOption {
            usable_with: Some(ProjectKindOptionUse { option_names: vec!["warm".to_owned()], value_combinations: combinations }),
            ..option("depth", "Depth", depths, Some("low"))
        },
        option("port", "Port", ProjectKindOptionType::Number, Some("5000")),
        option("enable-docker", "Enable container support", ProjectKindOptionType::YesNo, Some("false")),
    ]
}
