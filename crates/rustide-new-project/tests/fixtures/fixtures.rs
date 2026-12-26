//! Kinds of projects for the unit tests.

use rustide_host_protocol::{OfferedProjectKind, ProjectKindEdition};

/// Returns a kind with the short name `short_name` for `language`, with the label Common and one edition that has nothing to choose.
pub(crate) fn offered_kind(short_name: &str, language: Option<&str>) -> OfferedProjectKind {
    OfferedProjectKind {
        group: format!("River.{short_name}"),
        language: language.map(str::to_owned),
        short_names: vec![short_name.to_owned()],
        name: format!("The kind {short_name}"),
        description: Some("What its author says.".to_owned()),
        labels: vec!["Common".to_owned()],
        suggested_name: None,
        editions: vec![ProjectKindEdition { frameworks: Vec::new(), options: Vec::new() }],
    }
}
