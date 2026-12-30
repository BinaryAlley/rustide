//! Integration tests for [`SolutionExplorerProvider`]: the contract through which features give the Solution Explorer status glyphs, changed files and Git
//! submenu rows (GITLINK-001, GITLINK-002, GITLINK-020 to GITLINK-025).

use std::{
    cell::Cell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use gpui::{App, AppContext as _, TestAppContext};
use rustide_commands::{CommandId, MenuItem};
use rustide_user_interface::{
    RegistrationError, SolutionExplorerProvider, SolutionExplorerProviders, TreeMenuNode, TreeStatus, register_solution_explorer_provider,
};
use rustide_workspace::{FileKind, NodeKind};

/// A feature's state, which notifies its observers when the test changes it.
struct FeatureState {
    /// How often the test changed the state.
    changes: u32,
}

/// Returns a provider `id` that reads `state` and notifies when `state` does.
fn provider(id: &'static str, state: &gpui::Entity<FeatureState>) -> SolutionExplorerProvider {
    let observed = state.clone();
    SolutionExplorerProvider {
        id,
        file_status: Rc::new(|path, _| (path.extension().and_then(|extension| extension.to_str()) == Some("cs")).then_some(TreeStatus::Modified)),
        changed_files: Rc::new(|_| Some(Arc::from([PathBuf::from("/work/Shop/Customer.cs")]))),
        context_menu_rows: Rc::new(|node, _| match node.kind {
            NodeKind::File(FileKind::CSharp) => vec![MenuItem::Command(CommandId::new("git.stage"))],
            NodeKind::Solution
            | NodeKind::SolutionFolder
            | NodeKind::Project(_)
            | NodeKind::FailedProject
            | NodeKind::UnloadedProject
            | NodeKind::UnloadedProjectText
            | NodeKind::Dependencies
            | NodeKind::DependencyGroup(_)
            | NodeKind::Dependency(_)
            | NodeKind::PropertiesFolder
            | NodeKind::WebRootFolder
            | NodeKind::Folder
            | NodeKind::File(_) => Vec::new(),
        }),
        observe: Rc::new(move |app: &mut App, callback: Rc<dyn Fn(&mut App)>| app.observe(&observed, move |_, changed_app| callback(changed_app))),
    }
}

/// Registers `provider` in `app`.
fn register(app: &mut App, provider: SolutionExplorerProvider) -> Result<(), RegistrationError> {
    register_solution_explorer_provider(app, provider)
}

/// Returns the providers registered in `app`.
fn providers(app: &mut App) -> Vec<&'static str> {
    let service = SolutionExplorerProviders::global(app);
    let read = service.read(app);
    read.all().iter().map(|provider| provider.id).collect()
}

/// Covers GITLINK-001: a provider with an identifier that another provider has is refused and the first stays.
#[test]
fn register_solution_explorer_provider_when_called_twice_with_one_id_should_fail_and_keep_the_first() {
    // Arrange
    let context = TestAppContext::single();
    let state = context.update(|app| app.new(|_| FeatureState { changes: 0 }));

    // Act
    let (first, second) = context.update(|app| {
        let first = register(app, provider("git", &state));
        let second = register(app, provider("git", &state));
        (first, second)
    });

    // Assert
    assert_eq!(first, Ok(()));
    assert_eq!(second, Err(RegistrationError::DuplicateProvider { id: "git" }));
    assert_eq!(context.update(providers), ["git"]);
}

/// Covers GITLINK-001: providers may register in any order, which is the order the Solution Explorer keeps them in.
#[test]
fn register_solution_explorer_provider_when_features_register_in_any_order_should_keep_their_order() {
    // Arrange
    let context = TestAppContext::single();
    let state = context.update(|app| app.new(|_| FeatureState { changes: 0 }));

    // Act
    let registered = context.update(|app| {
        register(app, provider("first", &state))?;
        register(app, provider("second", &state))?;
        register(app, provider("third", &state))
    });

    // Assert
    assert_eq!(registered, Ok(()));
    assert_eq!(context.update(providers), ["first", "second", "third"]);
}

/// Covers GITLINK-020, GITLINK-024 and GITLINK-025: the provider's answers are its status of a file, its changed files and its menu rows for a node.
#[test]
fn register_solution_explorer_provider_when_called_should_answer_status_changed_files_and_menu_rows_from_memory() {
    // Arrange
    let context = TestAppContext::single();
    let state = context.update(|app| app.new(|_| FeatureState { changes: 0 }));
    context.update(|app| register(app, provider("git", &state))).expect("the id is new");
    let service = context.update(SolutionExplorerProviders::global);
    let customer = PathBuf::from("/work/Shop/Customer.cs");
    let readme = PathBuf::from("/work/Shop/readme.md");

    // Act
    let answers = context.read(|app| {
        let providers = service.read(app);
        let provider = providers.all().first().expect("the provider is registered");
        let status = |path: &Path| (provider.file_status)(path, app);
        let changed = (provider.changed_files)(app);
        let for_file = (provider.context_menu_rows)(TreeMenuNode { kind: NodeKind::File(FileKind::CSharp), path: Some(&customer) }, app);
        let for_folder = (provider.context_menu_rows)(TreeMenuNode { kind: NodeKind::Folder, path: Some(readme.parent().unwrap_or(&readme)) }, app);
        (status(&customer), status(&readme), changed, for_file, for_folder)
    });

    // Assert
    assert_eq!(answers.0, Some(TreeStatus::Modified));
    assert_eq!(answers.1, None);
    assert_eq!(answers.2, Some(Arc::from([PathBuf::from("/work/Shop/Customer.cs")])));
    assert_eq!(answers.3, [MenuItem::Command(CommandId::new("git.stage"))]);
    assert_eq!(answers.4, [], "a folder gets no rows from this provider");
}

/// Covers GITLINK-002: a change the provider observes reaches the observers of the providers.
#[test]
fn register_solution_explorer_provider_when_the_feature_changes_should_notify_its_observers() {
    // Arrange
    let context = TestAppContext::single();
    let state = context.update(|app| app.new(|_| FeatureState { changes: 0 }));
    let service = context.update(|app| {
        register(app, provider("git", &state)).expect("the id is new");
        SolutionExplorerProviders::global(app)
    });
    let notified = Rc::new(Cell::new(0_u32));
    let counted = Rc::clone(&notified);
    let subscription = context.update(|app| app.observe(&service, move |_, _| counted.set(counted.get().saturating_add(1))));

    // Act
    let before = notified.get();
    context.update(|app| {
        state.update(app, |feature, feature_context| {
            feature.changes = feature.changes.saturating_add(1);
            feature_context.notify();
        });
    });
    context.run_until_parked();

    // Assert
    assert!(notified.get() > before, "the feature's change reached the observers of the providers: {}", notified.get());
    drop(subscription);
}
