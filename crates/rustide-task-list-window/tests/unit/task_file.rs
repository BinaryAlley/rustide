//! Unit tests for [`TaskFile`].

use std::{collections::HashMap, path::Path, sync::Arc};

use crate::task_file::{FileKey, TaskFile, TaskProject};

/// Returns the file `name` in the folder `shop`, which belongs to the project `project` if one is named.
fn file(name: &str, project: Option<&str>) -> TaskFile {
    let folder = Path::new("shop");
    let owner = project.map(|known| Arc::new(TaskProject::new(known, &folder.join(format!("{known}.csproj")))));
    TaskFile::new(&folder.join(name), owner)
}

#[test]
fn key_of_when_a_path_leads_up_and_down_again_should_be_the_key_of_the_plain_path() {
    // Arrange
    let plain = Path::new("shop").join("app").join("Cart.cs");
    let winding = Path::new("shop").join("core").join("..").join("app").join("Cart.cs");
    let other = Path::new("shop").join("core").join("Cart.cs");

    // Act
    let keys = [&plain, &winding, &other].map(|path| FileKey::of(path));

    // Assert
    let [of_plain, of_winding, of_other] = keys;
    assert_eq!(of_plain, of_winding);
    assert_ne!(of_plain, of_other);
}

#[test]
fn as_path_when_what_is_kept_by_key_is_looked_for_should_lead_to_it_again() {
    // Arrange
    let key = FileKey::of(&Path::new("shop").join("Cart.cs"));
    let kept = HashMap::from([(key.clone(), 7)]);

    // Act
    let path = key.as_path();

    // Assert
    assert_eq!(path.to_str().and_then(|text| kept.get(text)), Some(&7));
}

#[test]
fn new_when_given_a_path_should_take_the_name_and_the_folder_apart() {
    // Arrange
    let folder = Path::new("Shop").join("App");
    let path = folder.join("Cart.cs");

    // Act
    let created = TaskFile::new(&path, None);

    // Assert
    assert_eq!((created.name.as_str(), created.folder.clone(), created.path.clone()), ("Cart.cs", folder.display().to_string(), path.clone()));
    assert_eq!(created.sort_path, path.display().to_string().to_lowercase());
    assert_eq!((created.project_name(), created.key.clone()), ("", FileKey::of(&path)));
}

#[test]
fn new_when_the_path_names_nothing_should_have_an_empty_name_and_folder() {
    // Arrange
    let path = Path::new("");

    // Act
    let created = TaskFile::new(path, None);

    // Assert
    assert_eq!((created.name.as_str(), created.folder.as_str()), ("", ""));
}

#[test]
fn project_name_when_the_file_belongs_to_a_project_should_be_its_name() {
    // Arrange
    let owned = file("Cart.cs", Some("Shop.App"));

    // Act
    let name = owned.project_name();

    // Assert
    assert_eq!(name, "Shop.App");
}

/// Covers TASKLIST-030: by project, then by path, without regard to capitals, and the files of no project last.
#[test]
fn order_when_files_differ_in_project_and_path_should_put_the_projects_first_by_name_and_then_the_paths() {
    // Arrange
    let mut files = [file("b.cs", None), file("x.cs", Some("Zebra")), file("B.cs", Some("apple")), file("a.cs", Some("apple")), file("A.cs", None)];

    // Act
    files.sort_by(|one, other| one.order().cmp(&other.order()));

    // Assert
    let seen = files.map(|sorted| (sorted.project_name().to_owned(), sorted.name.clone()));
    let expected = [("apple", "a.cs"), ("apple", "B.cs"), ("Zebra", "x.cs"), ("", "A.cs"), ("", "b.cs")];
    assert_eq!(seen, expected.map(|(project, name)| (project.to_owned(), name.to_owned())));
}
