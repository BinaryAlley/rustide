//! Unit tests for [`ProjectCreationRecord`].

use std::path::{MAIN_SEPARATOR, MAIN_SEPARATOR_STR};

use rustide_host_protocol::{
    CreateProjectOutcome, CreateProjectRequest, CreateProjectResponse, CreationRefusal, MessageFromHost, NewSolution, ProjectCreationPlannedNotification,
    RequestId,
};

use crate::{ProjectCreationProgress, ProjectCreationRecord};

/// The folder in which everything of these tests would be, which none of them touches.
const ROOT: &str = if cfg!(windows) { r"C:\Water" } else { "/water" };

/// Returns the absolute path of `relative_path`, which is written with `/`, below [`ROOT`].
fn place(relative_path: &str) -> String {
    format!("{ROOT}/{relative_path}").replace('/', MAIN_SEPARATOR_STR)
}

/// Returns the paths of `relative_paths` below [`ROOT`].
fn places(relative_paths: &[&str]) -> Vec<String> {
    relative_paths.iter().map(|relative_path| place(relative_path)).collect()
}

/// Returns the record of a request for the project `River/Gate` with the solution `River`.
fn record() -> ProjectCreationRecord {
    ProjectCreationRecord::new(CreateProjectRequest {
        request_id: RequestId::new(3),
        cache_folder: place("cache"),
        user_settings_folder: None,
        group: "River.Console".to_owned(),
        language: Some("C#".to_owned()),
        framework: None,
        project_name: "Gate".to_owned(),
        project_folder: place("River/Gate"),
        options: Vec::new(),
        solution: Some(NewSolution { name: "River".to_owned(), folder: place("River") }),
    })
}

/// Returns the plan of `files` and `folders`, which are absolute, for request `request_id`.
fn plan_of(request_id: u64, files: Vec<String>, folders: Vec<String>) -> ProjectCreationPlannedNotification {
    ProjectCreationPlannedNotification { request_id: RequestId::new(request_id), files, folders }
}

/// Returns a plan in which every place is right.
fn plan() -> ProjectCreationPlannedNotification {
    plan_of(3, places(&["River/Gate/Gate.csproj", "River/Gate/Source/Gate.cs", "River/River.slnx"]), places(&["River", "River/Gate", "River/Gate/Source"]))
}

/// Returns the message that carries `plan`.
fn planned(plan: ProjectCreationPlannedNotification) -> MessageFromHost {
    MessageFromHost::ProjectCreationPlannedNotification(plan)
}

/// Returns the response to request `request_id` that says `outcome`.
fn ended(request_id: u64, outcome: CreateProjectOutcome) -> MessageFromHost {
    MessageFromHost::CreateProjectResponse(CreateProjectResponse { request_id: RequestId::new(request_id), outcome })
}

/// Returns the outcome of a creation that did what [`plan`] says.
fn created() -> CreateProjectOutcome {
    CreateProjectOutcome::Created {
        project_paths: places(&["River/Gate/Gate.csproj"]),
        solution_path: Some(place("River/River.slnx")),
        file_to_open: Some(place("River/Gate/Source/Gate.cs")),
        left_out_steps: Vec::new(),
    }
}

/// Covers NEWPROJ-084: files in the project's folder, the solution file, and all folders on the way to them can be planned.
#[test]
fn take_when_every_place_of_a_plan_is_right_should_keep_the_plan() {
    // Arrange
    let cases = [
        ("a project with its solution", plan()),
        ("no new folder", plan_of(3, places(&["River/Gate/Gate.csproj"]), Vec::new())),
        ("a solution file in the older format", plan_of(3, places(&["River/Gate/Gate.csproj", "River/River.sln"]), Vec::new())),
        ("a folder above the solution's", plan_of(3, places(&["River/Gate/Gate.csproj"]), vec![ROOT.to_owned(), place("River")])),
        ("a name that only looks like the way up", plan_of(3, places(&["River/Gate/..Gate/...cs"]), places(&["River/Gate/..Gate"]))),
    ];

    for (case, plan) in cases {
        let mut record = record();

        // Act
        let progress = record.take(planned(plan.clone()));

        // Assert
        assert_eq!(progress, ProjectCreationProgress::Nothing, "case: {case}");
        assert_eq!(record.plan(), Some(&plan), "case: {case}");
    }
}

/// Covers NEWPROJ-087: one wrong place among right ones breaks the creation off, and then nothing of the plan may be taken away.
#[test]
fn take_when_a_plan_names_a_wrong_place_should_break_off_without_keeping_the_plan() {
    // Arrange
    let files = [
        ("a file beside the project's folder", place("River/beside.cs")),
        ("a file in a folder whose name begins like the project's", place("River/Gate2/a.cs")),
        ("a way up and out of the folder", format!("{}{separator}..{separator}a.cs", place("River/Gate"), separator = MAIN_SEPARATOR)),
        ("a way up that stays inside", place("River/Gate/Source/../a.cs")),
        ("a part that stays where it is", place("River/Gate/./a.cs")),
        ("a relative path", "a.cs".to_owned()),
        ("no path", String::new()),
        ("the project's folder itself", place("River/Gate")),
        ("a file in the solution's folder with another name", place("River/other.slnx")),
        ("a solution file elsewhere", place("River/Lake/River.slnx")),
        ("a file above everything", place("a.cs")),
        ("a second solution file", place("River/River.sln")),
    ];
    let folders = [
        ("a folder beside the project's", place("River/Lake")),
        ("a folder beside the solution's", place("Lake")),
        ("a folder with a way up", place("River/Gate/../Lake")),
        ("a relative folder", "Gate".to_owned()),
    ];
    let mut kept = Vec::new();

    for (case, plan) in files
        .into_iter()
        .map(|(case, file)| (case, plan_of(3, [plan().files, vec![file]].concat(), plan().folders)))
        .chain(folders.into_iter().map(|(case, folder)| (case, plan_of(3, plan().files, [plan().folders, vec![folder]].concat()))))
    {
        let mut record = record();

        // Act
        let progress = record.take(planned(plan));

        // Assert
        if !matches!(progress, ProjectCreationProgress::Broken { .. }) || record.plan().is_some() {
            kept.push(case);
        }
    }
    assert!(kept.is_empty(), "not broken off: {kept:?}");
}

/// Covers NEWPROJ-087: where no solution was asked for, its file has no right place outside the project's folder.
#[test]
fn take_when_no_solution_was_asked_for_should_break_off_at_a_file_outside_the_folder() {
    // Arrange
    let mut record = ProjectCreationRecord::new(CreateProjectRequest { solution: None, ..record().request().clone() });

    // Act
    let progress = record.take(planned(plan()));

    // Assert
    assert!(matches!(progress, ProjectCreationProgress::Broken { .. }), "unexpected progress: {progress:?}");
    assert_eq!(record.plan(), None);
}

/// Covers NEWPROJ-087: the first plan stays, since its files can be there.
#[test]
fn take_when_a_second_plan_comes_should_break_off_and_keep_the_first() {
    // Arrange
    let mut record = record();
    record.take(planned(plan()));

    // Act
    let progress = record.take(planned(plan_of(3, places(&["River/Gate/other.cs"]), Vec::new())));

    // Assert
    assert!(matches!(progress, ProjectCreationProgress::Broken { .. }), "unexpected progress: {progress:?}");
    assert_eq!(record.plan(), Some(&plan()));
}

/// Covers NEWPROJ-085: after a plan the creation ends as the host says; the plan stays for whoever cleans up.
#[test]
fn take_when_the_creation_ends_after_its_plan_should_return_the_outcome() {
    // Arrange
    let outcomes = [created(), CreateProjectOutcome::Cancelled, CreateProjectOutcome::Failed { message: "the disk is full".to_owned() }];

    for outcome in outcomes {
        let mut record = record();
        record.take(planned(plan()));

        // Act
        let progress = record.take(ended(3, outcome.clone()));

        // Assert
        assert_eq!(progress, ProjectCreationProgress::Ended(outcome.clone()));
        assert_eq!(record.plan(), Some(&plan()), "outcome: {outcome:?}");
    }
}

/// Covers NEWPROJ-084 and NEWPROJ-085: what can end without a plan does.
#[test]
fn take_when_the_creation_ends_before_a_plan_should_return_the_outcome() {
    // Arrange
    let outcomes = [
        CreateProjectOutcome::Refused { reason: CreationRefusal::AlreadyExists { path: place("River/Gate/Gate.csproj") } },
        CreateProjectOutcome::Cancelled,
        CreateProjectOutcome::Failed { message: "the kind cannot be read".to_owned() },
    ];

    for outcome in outcomes {
        let mut record = record();

        // Act
        let progress = record.take(ended(3, outcome.clone()));

        // Assert
        assert_eq!(progress, ProjectCreationProgress::Ended(outcome));
        assert_eq!(record.plan(), None);
    }
}

/// Covers NEWPROJ-087: a success without a plan, or one that names a file that nobody planned, is none.
#[test]
fn take_when_the_creation_says_more_than_its_plan_should_break_off() {
    // Arrange
    let other = |project: &str, solution: &str, file: &str| CreateProjectOutcome::Created {
        project_paths: places(&["River/Gate/Gate.csproj", project]),
        solution_path: Some(place(solution)),
        file_to_open: Some(place(file)),
        left_out_steps: Vec::new(),
    };
    let (project, solution, file) = ("River/Gate/Gate.csproj", "River/River.slnx", "River/Gate/Source/Gate.cs");
    let cases = [
        ("no plan", None, created()),
        ("another project", Some(plan()), other("River/Gate/Lake.csproj", solution, file)),
        ("another solution", Some(plan()), other(project, "River/Lake.slnx", file)),
        ("another file to open", Some(plan()), other(project, solution, "secret.txt")),
        ("a folder to open", Some(plan()), other(project, solution, "River/Gate/Source")),
    ];

    for (case, plan, outcome) in cases {
        let mut record = record();
        if let Some(plan) = plan.clone() {
            record.take(planned(plan));
        }

        // Act
        let progress = record.take(ended(3, outcome));

        // Assert
        assert!(matches!(progress, ProjectCreationProgress::Broken { .. }), "case: {case}, unexpected progress: {progress:?}");
        assert_eq!(record.plan(), plan.as_ref(), "case: {case}");
    }
}

/// Covers NEWPROJ-087: the response has the planned solution file exactly when a solution was asked for. Another planned file in its place would be changed as
/// a solution file, and a missing one would leave a solution that nobody opens.
#[test]
fn take_when_the_solution_of_the_response_is_not_the_one_asked_for_should_break_off_and_keep_the_plan() {
    // Arrange
    let without_solution = || ProjectCreationRecord::new(CreateProjectRequest { solution: None, ..record().request().clone() });
    let plan_without_solution = plan_of(3, places(&["River/Gate/Gate.csproj", "River/Gate/River.slnx"]), places(&["River/Gate"]));
    let with_solution = |solution: Option<&str>| CreateProjectOutcome::Created {
        project_paths: places(&["River/Gate/Gate.csproj"]),
        solution_path: solution.map(place),
        file_to_open: None,
        left_out_steps: Vec::new(),
    };
    let cases = [
        ("none although one was asked for", record(), plan(), None),
        ("a planned code file", record(), plan(), Some("River/Gate/Source/Gate.cs")),
        ("the project file", record(), plan(), Some("River/Gate/Gate.csproj")),
        ("a solution file of the kind although none was asked for", without_solution(), plan_without_solution.clone(), Some("River/Gate/River.slnx")),
        ("the project file although none was asked for", without_solution(), plan_without_solution, Some("River/Gate/Gate.csproj")),
    ];
    let mut problems = Vec::new();

    for (case, mut record, plan, solution) in cases {
        record.take(planned(plan.clone()));

        // Act
        let progress = record.take(ended(3, with_solution(solution)));

        // Assert
        if !matches!(progress, ProjectCreationProgress::Broken { .. }) || record.plan() != Some(&plan) {
            problems.push(format!("case: {case}: {progress:?}"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers NEWPROJ-087: a refusal says that nothing was written, which nobody believes after a plan.
#[test]
fn take_when_the_creation_is_refused_after_its_plan_should_break_off_and_keep_the_plan() {
    // Arrange
    let mut record = record();
    record.take(planned(plan()));

    // Act
    let progress = record.take(ended(3, CreateProjectOutcome::Refused { reason: CreationRefusal::NoProject }));

    // Assert
    assert!(matches!(progress, ProjectCreationProgress::Broken { .. }), "unexpected progress: {progress:?}");
    assert_eq!(record.plan(), Some(&plan()));
}

/// Covers NEWPROJ-087: messages about a request that nobody made change nothing, and the right ones count afterwards.
#[test]
fn take_when_a_message_is_about_another_request_should_leave_it_out() {
    // Arrange
    let mut record = record();
    let other_plan = plan_of(4, places(&["River/Gate/other.cs"]), Vec::new());

    // Act
    let strangers = [record.take(planned(other_plan)), record.take(ended(2, CreateProjectOutcome::Cancelled))];
    let progress = [record.take(planned(plan())), record.take(ended(3, created()))];

    // Assert
    assert_eq!(strangers, [ProjectCreationProgress::Nothing, ProjectCreationProgress::Nothing]);
    assert_eq!(progress, [ProjectCreationProgress::Nothing, ProjectCreationProgress::Ended(created())]);
    assert_eq!(record.plan(), Some(&plan()));
}

/// Covers NEWPROJ-087: nothing counts after the response, and nothing after the host broke a rule.
#[test]
fn take_when_the_creation_is_over_should_leave_out_everything() {
    // Arrange
    let cases = [("a response", ended(3, CreateProjectOutcome::Cancelled)), ("a broken rule", ended(3, created()))];

    for (case, last) in cases {
        let mut record = record();
        let end = record.take(last);

        // Act
        let progress = [record.take(planned(plan())), record.take(ended(3, created()))];

        // Assert
        assert_ne!(end, ProjectCreationProgress::Nothing, "case: {case}: the creation did not end");
        assert_eq!(progress, [ProjectCreationProgress::Nothing, ProjectCreationProgress::Nothing], "case: {case}");
        assert_eq!(record.plan(), None, "case: {case}");
    }
}
