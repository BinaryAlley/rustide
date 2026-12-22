//! Unit tests for the rows of the two lists (CONTAINERS-020 to CONTAINERS-033, CONTAINERS-091).

use std::{collections::BTreeSet, path::Path};

use crate::{
    container_entry::ContainerEntry,
    fixtures::{container_id, image_id},
    image_entry::ImageEntry,
    list_row::{ListRow, RowKind},
    list_rows::{container_rows, container_text, image_rows},
};

/// Returns a container called `name` of the image `image`, in the Compose project `project`.
fn container(digit: char, name: &str, image: &str, project: Option<&str>) -> ContainerEntry {
    let id = container_id(digit);
    ContainerEntry {
        id: id.clone(),
        passable_id: Some(id),
        name: name.to_owned(),
        image: image.to_owned(),
        state: "running".to_owned(),
        compose_project: project.map(str::to_owned),
    }
}

/// Returns an image with the whole name `reference`, or without a name.
fn image(digit: char, reference: Option<&str>) -> ImageEntry {
    ImageEntry { id: image_id(digit), reference: reference.map(str::to_owned), passable_name: reference.map(str::to_owned) }
}

/// Returns each of `rows` as its text, indented by its depth, with a mark at a closed group.
fn texts(rows: &[ListRow]) -> Vec<String> {
    let mark = |row: &ListRow| if row.kind == RowKind::Group && !row.is_expanded { " (closed)" } else { "" };
    rows.iter().map(|row| format!("{}{}{}", "  ".repeat(row.depth()), row.text, mark(row))).collect()
}

/// Covers CONTAINERS-021 and CONTAINERS-023: projects by name, the others last, and the rows of a group without regard to letter case.
#[test]
fn container_rows_when_grouped_should_put_each_project_in_a_group_and_the_others_last() {
    // Arrange
    let entries = [
        container('a', "web", "zeta/web:1", Some("shop")),
        container('b', "tool", "Beta/tool:1", None),
        container('c', "database", "alpha/database:1", Some("shop")),
        container('d', "cache", "alpha/cache:1", Some("archive")),
        container('e', "other", "alpha/other:1", None),
    ];

    // Act
    let rows = container_rows(&entries, &BTreeSet::new(), true, "");

    // Assert
    let expected = [
        "archive",
        "  alpha/cache:1 (cache)",
        "shop",
        "  alpha/database:1 (database)",
        "  zeta/web:1 (web)",
        "Other Containers",
        "  alpha/other:1 (other)",
        "  Beta/tool:1 (tool)",
    ];
    assert_eq!(texts(&rows), expected);
    assert_eq!(rows.iter().map(|row| row.kind).filter(|kind| *kind != RowKind::Group).collect::<Vec<_>>(), [3, 2, 0, 4, 1].map(RowKind::Container));
}

/// Covers CONTAINERS-024 and CONTAINERS-092.
#[test]
fn container_rows_when_a_group_is_closed_or_grouping_is_off_should_leave_out_rows_or_groups() {
    // Arrange
    let entries = [container('a', "web", "sample/web:1", Some("shop")), container('b', "tool", "sample/tool:1", None)];
    let closed = BTreeSet::from(["shop".to_owned()]);

    // Act
    let with_closed_group = container_rows(&entries, &closed, true, "");
    let without_groups = container_rows(&entries, &closed, false, "");
    let of_nothing = container_rows(&[], &closed, true, "");

    // Assert
    assert_eq!(texts(&with_closed_group), ["shop (closed)", "Other Containers", "  sample/tool:1 (tool)"]);
    assert_eq!(texts(&without_groups), ["Other Containers", "  sample/tool:1 (tool)", "  sample/web:1 (web)"]);
    assert_eq!(of_nothing, Vec::new());
}

/// Covers CONTAINERS-091: every name of the format is replaced once, and what it stands for is not read as a name again.
#[test]
fn container_text_when_a_format_is_set_should_replace_its_names_and_keep_the_rest() {
    // Arrange
    let plain = container('a', "web", "sample/web:1", Some("shop"));
    let tricky = container('b', "{ImageName}", "{ContainerName}", None);
    let cases = [
        (&plain, "", "sample/web:1 (web)"),
        (&plain, "   ", "sample/web:1 (web)"),
        (&plain, "{ContainerName}", "web"),
        (&plain, "{ContainerName} - {ContainerID} - {ImageName} - {ProjectName}", "web - aaaaaaaaaaaa - sample/web:1 - shop"),
        (&plain, "{containername} {Other} {{ContainerName}} {", "{containername} {Other} {web} {"),
        (&tricky, "{ContainerName}|{ImageName}|{ProjectName}|", "{ImageName}|{ContainerName}||"),
    ];

    for (entry, format, expected) in cases {
        // Act
        let text = container_text(entry, format);

        // Assert
        assert_eq!(text, expected, "format: {format:?}");
    }
}

/// Covers CONTAINERS-030 to CONTAINERS-033: the default registry first, the others by name, the images without a name last.
#[test]
fn image_rows_when_images_come_from_several_registries_should_group_them_by_registry() {
    // Arrange
    let entries = [
        image('1', None),
        image('2', Some("registry.example.test/sample/database:15")),
        image('3', Some("sample/web-shop:1.0")),
        image('4', Some("another.example.test/tools/build:2")),
        image('5', Some("sample/api:2.1")),
    ];
    let closed = BTreeSet::from(["registry.example.test".to_owned()]);

    // Act
    let rows = image_rows(&entries, &closed);

    // Assert
    let expected = [
        "docker.io",
        "  sample/api:2.1",
        "  sample/web-shop:1.0",
        "another.example.test",
        "  tools/build:2",
        "registry.example.test (closed)",
        "Untagged",
        "  111111111111",
    ];
    assert_eq!(texts(&rows), expected);
    assert_eq!(image_rows(&[], &closed), Vec::new());
}

/// Covers CONTAINERS-023, CONTAINERS-032 and CONTAINERS-130: the glyph of each row of the two lists is one of our own drawings.
#[test]
fn container_rows_and_image_rows_when_called_should_name_only_icons_we_drew() {
    // Arrange
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/source");
    let states = ["running", "paused", "exited", "created", "restarting", "removing", "dead", "a state of tomorrow"];
    let entries: Vec<ContainerEntry> = states
        .into_iter()
        .zip('a'..)
        .map(|(state, digit)| ContainerEntry { state: state.to_owned(), ..container(digit, "web", "sample/web:1", Some("shop")) })
        .collect();
    let images = [image('1', None), image('2', Some("sample/web-shop:1.0"))];

    // Act
    let mut rows = container_rows(&entries, &BTreeSet::new(), true, "");
    rows.extend(image_rows(&images, &BTreeSet::new()));

    // Assert
    let icons: BTreeSet<&str> = rows.iter().map(|row| row.icon).collect();
    let missing: Vec<&str> = icons.iter().copied().filter(|icon| !sources.join(format!("{icon}.pcraft")).is_file()).collect();
    assert_eq!(missing, Vec::<&str>::new());
    assert_eq!(icons.len(), 6, "a running, a paused and a stopped container, a group, a registry and an image: {icons:?}");
}
