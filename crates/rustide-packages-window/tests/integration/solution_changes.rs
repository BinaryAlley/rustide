//! Behavior tests for the NuGet window of the solution when the solution changes, when several projects are changed at once and when something of that fails
//! (NUGET-094, NUGET-098, NUGET-099, NUGET-066). They were written from the specification alone (AGENTS.md rule 48).

use std::{cell::RefCell, fs};

use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_host_protocol::{
    MessageFromHost, MessageToHost, PackageFailure, PackageIdentity, PackageLicenseDemand, PreparePackageChangeOutcome, PreparePackageChangeResponse, RequestId,
};
use serde_json::{Value, json};

use crate::{
    several_projects::{ProjectOnDisk, SeveralProjects, central_text},
    shop_host::ShopHost,
};

/// The first project.
const APP: ProjectOnDisk = ProjectOnDisk::new("Shop/App/App.csproj", "1.0.0");

/// The second one.
const BASE: ProjectOnDisk = ProjectOnDisk::new("Shop/Base/Base.csproj", "1.0.0");

/// The third one.
const TOOLS: ProjectOnDisk = ProjectOnDisk::new("Shop/Tools/Tools.csproj", "0.9.0");

/// The fourth one.
const WEB: ProjectOnDisk = ProjectOnDisk::new("Shop/Web/Web.csproj", "1.1.0");

/// Returns a host for which every project wants the license of Tea.Leaves accepted.
fn host_with_license() -> ShopHost {
    let package = PackageIdentity { name: "Tea.Leaves".to_owned(), version: "4.0.0".to_owned() };
    let demand = PackageLicenseDemand { package, authors: None, license: None };
    ShopHost {
        change: Some(PreparePackageChangeOutcome::Prepared { effects: Vec::new(), licenses: vec![demand], still_needed: Vec::new() }),
        ..ShopHost::default()
    }
}

/// Returns how often the text `text` stands as a line of its own in the question `asked`.
fn count_lines(asked: &Value, text: &str) -> usize {
    let items = asked.get("items").and_then(Value::as_array).into_iter().flatten();
    items.filter(|item| item.get("text") == Some(&json!(text))).count()
}

/// Covers NUGET-099: a project that is added comes into the lists, and only its packages are asked for.
#[test]
fn table_when_a_project_is_added_should_have_it_without_asking_for_the_others_again() {
    // Arrange
    let mut several = SeveralProjects::new(ShopHost::default(), &[APP, WEB]).expect("the shell starts");
    several.shell.answers.alpha_versions.push((TOOLS.name(), Some(TOOLS.alpha)));
    several.files.write(TOOLS.path, TOOLS.text_with(TOOLS.alpha));
    several.select("installed", "Alpha");
    let asked_before = several.asked_projects().len();

    // Act
    several.take_solution_with(&[APP, TOOLS, WEB]).expect("the solution can be read");
    several.evaluate(&TOOLS).expect("the shell listens");
    several.shell.wait_until(|_| several.table(CommandOrigin::User, "installed") == ["1.0.0", "0.9.0", "1.1.0"]);

    // Assert
    assert_eq!(several.table(CommandOrigin::User, "name"), ["App", "Tools", "Web"]);
    let asked = several.asked_projects().split_off(asked_before);
    assert!(!asked.is_empty() && asked.iter().all(|project| project == "Tools.csproj"), "{asked:?}");
}

/// Covers NUGET-099: a project that was changed is listed as it is now, and only its packages are asked for.
#[test]
fn table_when_a_project_is_changed_should_follow_without_asking_for_the_others_again() {
    // Arrange
    let mut several = SeveralProjects::new(ShopHost::default(), &[APP, WEB]).expect("the shell starts");
    several.select("installed", "Alpha");
    let asked_before = several.asked_projects().len();
    let changed = ProjectOnDisk { alpha: "1.2.0", ..APP };
    several.files.write(changed.path, changed.text_with(changed.alpha));
    several.shell.answers.alpha_versions = vec![(APP.name(), Some(changed.alpha)), (WEB.name(), Some(WEB.alpha))];

    // Act
    several.evaluate(&changed).expect("the shell listens");
    several.shell.wait_until(|_| several.table(CommandOrigin::User, "installed") == ["1.2.0", "1.1.0"]);

    // Assert
    assert_eq!(several.shell.column("version").first(), Some(&json!("1.2.0")), "the row has the highest version");
    let asked = several.asked_projects().split_off(asked_before);
    assert!(asked.iter().all(|project| project == "App.csproj"), "{asked:?}");
}

/// Covers NUGET-099: a project that is removed goes out of the lists, with the packages that only it has, and nothing is asked for again.
#[test]
fn lists_when_a_project_is_removed_should_lose_it_without_asking_for_the_others_again() {
    // Arrange
    let further_packages = vec![("Tools", "Only.Tea", "7.7.7")];
    let several = SeveralProjects::new(ShopHost { further_packages, ..ShopHost::default() }, &[APP, TOOLS, WEB]).expect("the shell starts");
    several.select("installed", "Alpha");
    let had_package = several.shell.column("name").contains(&json!("Only.Tea"));
    let asked_before = several.asked_projects().len();

    // Act
    several.take_solution_with(&[APP, WEB]).expect("the solution can be read");
    several.shell.wait_until(|_| several.table(CommandOrigin::User, "name") == ["App", "Web"]);
    several.shell.settle();

    // Assert
    assert!(had_package, "the package was there before");
    assert!(!several.shell.column("name").contains(&json!("Only.Tea")), "{:?}", several.shell.column("name"));
    assert_eq!(several.asked_projects().split_off(asked_before), Vec::<String>::new());
}

/// Covers NUGET-099: when a project of the running change is removed before the files are written, nothing is written, and the message names it.
#[test]
fn change_when_one_of_its_projects_is_removed_meanwhile_should_write_nothing_and_name_it() {
    // Arrange
    let several = SeveralProjects::new(host_with_license(), &[APP, TOOLS, WEB]).expect("the shell starts");
    several.choose_for(&[APP, TOOLS]);
    several.shell.run("packages.install", &[]);
    several.wait_for_question("packages.accept-licenses");

    // Act
    several.take_solution_with(&[APP, WEB]).expect("the solution can be read");
    if several.question(CommandOrigin::User)["id"].is_number() {
        several.answer(CommandOrigin::User, "accept");
    }
    let (result, message) = several.wait_for_end();

    // Assert
    assert_eq!(result, "failed", "{message}");
    assert!(message.contains("Tools"), "{message}");
    assert_eq!(several.changed_files(), Vec::<&str>::new());
    assert!(several.turns.restored_for.borrow().is_empty(), "nothing was written, so nothing is restored");
}

/// Covers NUGET-099: a project that the running change does not concern can come or go meanwhile, and is not changed.
#[test]
fn change_when_another_project_comes_or_goes_meanwhile_should_go_on() {
    let cases = [("removed", vec![APP, TOOLS, WEB], vec![APP, TOOLS]), ("added", vec![APP, TOOLS], vec![APP, TOOLS, WEB])];
    for (case, before, after) in cases {
        // Arrange
        let several = SeveralProjects::new(host_with_license(), &before).expect("the shell starts");
        several.files.write(WEB.path, WEB.text_with(WEB.alpha));
        several.choose_for(&[APP, TOOLS]);
        several.let_restore_succeed();
        several.shell.run("packages.install", &[]);
        several.wait_for_question("packages.accept-licenses");
        several.take_solution_with(&after).expect("the solution can be read");
        if case == "added" {
            several.evaluate(&WEB).expect("the shell listens");
        }

        // Act
        several.answer(CommandOrigin::User, "accept");
        let (result, message) = several.wait_for_end();

        // Assert
        assert_eq!(result, "succeeded", "{case}: {message}");
        assert_eq!(several.changed_files(), [APP.path, TOOLS.path], "{case}");
        assert_eq!(several.text(WEB.path), WEB.text_with(WEB.alpha), "{case}");
    }
}

/// Covers NUGET-098: there is one preview with each project under its name, then one question about the licenses with each package once, then one restore.
#[test]
fn change_when_several_projects_are_checked_should_ask_each_question_once() {
    // Arrange
    let several = SeveralProjects::new(host_with_license(), &[APP, TOOLS, WEB]).expect("the shell starts");
    several.shell.run("packages.toggle-preview", &[]);
    several.choose_for(&[APP, TOOLS, WEB]);
    several.let_restore_succeed();

    // Act
    several.shell.run("packages.install", &[]);
    several.wait_for_question("packages.preview-changes");
    let tried = several.tried_projects();
    let previewed = several.question(CommandOrigin::User);
    several.answer(CommandOrigin::User, "apply");
    several.wait_for_question("packages.accept-licenses");
    let licensed = several.question(CommandOrigin::User);
    several.answer(CommandOrigin::User, "accept");
    // A second question of either kind would never be answered, and the change would not end.
    let (result, message) = several.wait_for_end();

    // Assert
    assert_eq!(result, "succeeded", "{message}");
    assert_eq!(tried, ["App.csproj", "Tools.csproj", "Web.csproj"], "each is tried out before anybody is asked");
    assert_eq!(["App", "Tools", "Web"].map(|name| count_lines(&previewed, name)), [1, 1, 1], "{previewed}");
    assert_eq!(count_lines(&licensed, "Tea.Leaves"), 1, "{licensed}");
    assert_eq!(several.changed_files(), [APP.path, TOOLS.path, WEB.path]);
    assert_eq!(several.turns.restored_for.borrow().len(), 1);
}

/// Covers NUGET-098 and NUGET-033: declining the licenses, or cancelling the preview, leaves every project as it is.
#[test]
fn change_when_a_question_about_several_projects_is_declined_should_change_none() {
    for (kind, given) in [("packages.preview-changes", "cancel"), ("packages.accept-licenses", "decline")] {
        // Arrange
        let several = SeveralProjects::new(host_with_license(), &[APP, TOOLS]).expect("the shell starts");
        if kind == "packages.preview-changes" {
            several.shell.run("packages.toggle-preview", &[]);
        }
        several.choose_for(&[APP, TOOLS]);
        several.shell.run("packages.install", &[]);
        several.wait_for_question(kind);

        // Act
        several.answer(CommandOrigin::User, given);
        let (result, message) = several.wait_for_end();

        // Assert
        assert_eq!(result, "canceled", "{kind}: {message}");
        assert_eq!(several.changed_files(), Vec::<&str>::new(), "{kind}");
        assert!(several.turns.restored_for.borrow().is_empty(), "{kind}");
    }
}

/// Covers NUGET-098: when any one of four files cannot be written, those that were written before it get their former texts back, and the message names it.
#[test]
fn change_when_one_of_four_files_cannot_be_written_should_leave_all_as_they_were() {
    let projects = [APP, BASE, TOOLS, WEB];
    for protected in projects {
        // Arrange
        let several = SeveralProjects::new(ShopHost::default(), &projects).expect("the shell starts");
        several.choose_for(&projects);
        let path = several.files.path(protected.path);
        let former = fs::metadata(&path).expect("the project file is there").permissions();
        let mut read_only = former.clone();
        read_only.set_readonly(true);
        fs::set_permissions(&path, read_only).expect("the file can be protected");

        // Act
        several.shell.run("packages.install", &[]);
        let (result, message) = several.wait_for_end();

        // Assert
        fs::set_permissions(&path, former).expect("the protection can be taken away");
        assert_eq!(result, "failed", "{protected:?}: {message}");
        assert!(message.contains(protected.name()), "{protected:?}: {message}");
        assert_eq!(several.changed_files(), Vec::<&str>::new(), "{protected:?}");
        assert!(several.turns.restored_for.borrow().is_empty(), "{protected:?}: nothing is changed, so nothing is restored");
    }
}

/// Covers NUGET-098: when a project file cannot be written, the central file of other projects gets its former text back too.
#[test]
fn change_when_a_project_cannot_be_written_should_take_the_central_file_of_others_back() {
    // Arrange
    let central = "Shop/Central/Directory.Packages.props";
    let projects = [APP.following(central), BASE.following(central), WEB];
    let several = SeveralProjects::new(ShopHost::default(), &projects).expect("the shell starts");
    several.choose_for(&projects);
    let path = several.files.path(WEB.path);
    let former = fs::metadata(&path).expect("the project file is there").permissions();
    let mut read_only = former.clone();
    read_only.set_readonly(true);
    fs::set_permissions(&path, read_only).expect("the file can be protected");

    // Act
    several.shell.run("packages.install", &[]);
    let (result, message) = several.wait_for_end();

    // Assert
    fs::set_permissions(&path, former).expect("the protection can be taken away");
    assert_eq!(result, "failed", "{message}");
    assert_eq!(several.changed_files(), Vec::<&str>::new());
}

/// Covers NUGET-098: a central file that several of the projects follow gets the new version once, and their own files stay.
#[test]
fn change_when_several_projects_follow_one_central_file_should_change_it_once() {
    // Arrange
    let central = "Shop/Directory.Packages.props";
    let projects = [APP.following(central), BASE.following(central)];
    let several = SeveralProjects::new(ShopHost::default(), &projects).expect("the shell starts");
    several.choose_for(&projects);
    several.let_restore_succeed();

    // Act
    several.shell.run("packages.install", &[]);
    let (result, message) = several.wait_for_end();

    // Assert
    assert_eq!(result, "succeeded", "{message}");
    assert_eq!(several.text(central), central_text("1.2.0"));
    assert_eq!(projects.map(|project| several.text(project.path)), projects.map(|project| project.text_with(project.alpha)));
    assert_eq!(several.turns.restored_for.borrow().len(), 1);
}

/// Covers NUGET-094 and NUGET-101: a project whose packages cannot be read is named, and the packages of the others are listed all the same.
#[test]
fn lists_when_the_packages_of_one_project_cannot_be_read_should_name_it_and_have_the_others() {
    // Arrange
    let unreadable_projects = vec![("Tools", "The notes are torn.".to_owned())];

    // Act
    let several = SeveralProjects::new(ShopHost { unreadable_projects, ..ShopHost::default() }, &[APP, TOOLS, WEB]).expect("the shell starts");

    // Assert
    let troubles = several.shell.state("/projectTroubles");
    assert_eq!(troubles.as_array().map(Vec::len), Some(1), "{troubles}");
    let text = troubles.to_string();
    assert!(text.contains("Tools") && text.contains("The notes are torn."), "{troubles}");
    assert!(several.shell.column("name").contains(&json!("Alpha")), "{:?}", several.shell.column("name"));
    several.select("installed", "Alpha");
    assert_eq!(several.table(CommandOrigin::User, "name"), ["App", "Web"], "the table has the projects whose packages are known");
}

/// Covers NUGET-094: only when the packages of no project can be read is there no list, and the reason is told.
#[test]
fn lists_when_the_packages_of_no_project_can_be_read_should_tell_the_reason() {
    // Arrange
    let unreadable_projects = [APP, WEB].map(|project| (project.name(), "The notes are torn.".to_owned())).into();

    // Act
    let several = SeveralProjects::new(ShopHost { unreadable_projects, ..ShopHost::default() }, &[APP, WEB]).expect("the shell starts");

    // Assert
    assert_eq!(several.shell.column("name"), Vec::<Value>::new());
    assert!(several.shell.state("").to_string().contains("The notes are torn."), "{}", several.shell.state(""));
}

/// Covers NUGET-066 and NUGET-098: an answer to a request that was never sent counts for no project. The change waits for the right ones, and each of them
/// counts.
#[test]
fn change_when_the_host_answers_for_a_project_that_nobody_asked_for_should_ignore_it() {
    // Arrange
    let several = SeveralProjects::new(ShopHost { is_silent_about_changes: true, ..ShopHost::default() }, &[APP, TOOLS]).expect("the shell starts");
    several.choose_for(&[APP, TOOLS]);
    several.let_restore_succeed();
    several.shell.run("packages.install", &[]);
    let asked =
        || several.shell.asked(|message| if let MessageToHost::PreparePackageChangeRequest(request) = message { Some(request.request_id) } else { None });
    let send = |request_id: RequestId| {
        let outcome = PreparePackageChangeOutcome::Prepared { effects: Vec::new(), licenses: Vec::new(), still_needed: Vec::new() };
        let answer = MessageFromHost::PreparePackageChangeResponse(PreparePackageChangeResponse { request_id, outcome });
        several.shell.process.borrow_mut().as_mut().is_some_and(|process| process.send(&answer).is_ok())
    };
    several.shell.wait_until(|_| !asked().is_empty());

    // Act
    let was_sent = [u64::MAX, u64::MAX - 1].map(|number| send(RequestId::new(number)));
    for _ in 0..20 {
        several.shell.work();
    }
    let (is_changing, changed) = (several.shell.state("/isChanging"), several.changed_files());
    let answered = RefCell::new(Vec::new());
    several.shell.wait_until(|shell| {
        let next = asked().into_iter().find(|request_id| !answered.borrow().contains(request_id));
        if let Some(request_id) = next {
            assert!(send(request_id), "the host is still there");
            answered.borrow_mut().push(request_id);
        }
        shell.state("/isChanging") == false
    });
    let (result, message) = several.wait_for_end();

    // Assert
    assert_eq!((was_sent, is_changing, changed), ([true, true], json!(true), Vec::new()));
    assert_eq!((answered.borrow().len(), result.as_str()), (2, "succeeded"), "{message}");
    assert_eq!(several.changed_files(), [APP.path, TOOLS.path]);
}

/// Covers NUGET-098: what does not fit one project keeps all of them as they are.
#[test]
fn change_when_it_does_not_fit_one_project_should_change_none() {
    // Arrange
    let failed = PreparePackageChangeOutcome::Failed { failure: PackageFailure::Failed { message: "NU1202: Alpha does not fit".to_owned() } };
    let several = SeveralProjects::new(ShopHost { changes_of: vec![("Tools", failed)], ..ShopHost::default() }, &[APP, TOOLS, WEB]).expect("the shell starts");
    several.choose_for(&[APP, TOOLS, WEB]);

    // Act
    let outcome = several.shell.run("packages.install", &[]);
    let (result, message) = several.wait_for_end();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(result, "failed", "{message}");
    assert_eq!(several.changed_files(), Vec::<&str>::new());
    assert!(several.turns.restored_for.borrow().is_empty());
}
