//! The [`ContainerDescription`] type.

use serde_json::{Map, Value};

use crate::{
    clean_text::{LINE_LIMIT, LONG_LINE_LIMIT, clean_line},
    detail_table::DetailTable,
    engine_json::{indented, parse_value, text_of},
    error::EngineError,
};

/// What the client says about one container, as the tables of the detail tabs (CONTAINERS-013). Every text is cleaned (CONTAINERS-113).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ContainerDescription {
    /// The variables of the container's configuration, in their order: name and value (CONTAINERS-040).
    pub(crate) environment: DetailTable,
    /// The labels, sorted by name: name and value (CONTAINERS-041).
    pub(crate) labels: DetailTable,
    /// The mappings of ports, sorted by the container's port: container port, host port, host address and protocol (CONTAINERS-042).
    pub(crate) ports: DetailTable,
    /// The mounts, in their order: type, source, destination, permissions and driver (CONTAINERS-043).
    pub(crate) volumes: DetailTable,
    /// The lines of the description as the client printed it, indented by two spaces (CONTAINERS-044).
    pub(crate) details: DetailTable,
}

impl ContainerDescription {
    /// Returns the description that the client printed as `output`: a list with one object, or the object alone. Fields that are absent or of another type
    /// than expected give empty tables (CONTAINERS-112).
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::NotUnderstood`] when the output is no such JSON.
    pub(crate) fn parse(output: &[u8]) -> Result<Self, EngineError> {
        let (object, details) = described_object(output)?;
        let configuration = object.get("Config").and_then(Value::as_object);
        let variables = configuration.and_then(|fields| fields.get("Env")).and_then(Value::as_array);
        let port_map = object.get("NetworkSettings").and_then(Value::as_object).and_then(|settings| settings.get("Ports")).and_then(Value::as_object);
        let mounts = object.get("Mounts").and_then(Value::as_array);
        Ok(Self {
            environment: DetailTable::of_first(variables.into_iter().flatten().filter_map(Value::as_str).map(variable_row).collect()),
            labels: labels_table(configuration),
            ports: DetailTable::of_first(port_map.map(port_rows).unwrap_or_default()),
            volumes: DetailTable::of_first(mounts.into_iter().flatten().filter_map(Value::as_object).map(mount_row).collect()),
            details,
        })
    }
}

/// Returns the object that the client printed as `output` to describe one container or image, with the lines of the whole output for Details.
///
/// # Errors
///
/// Returns [`EngineError::NotUnderstood`] when the output is neither a list whose first entry is an object nor an object.
pub(crate) fn described_object(output: &[u8]) -> Result<(Map<String, Value>, DetailTable), EngineError> {
    let text = String::from_utf8_lossy(output);
    let object = match parse_value(text.trim()) {
        Some(Value::Object(object)) => object,
        Some(Value::Array(entries)) => match entries.into_iter().next() {
            Some(Value::Object(object)) => object,
            Some(_) | None => return Err(EngineError::NotUnderstood),
        },
        Some(_) | None => return Err(EngineError::NotUnderstood),
    };
    let lines = indented(text.trim()).iter().map(|line| clean_line(line, LONG_LINE_LIMIT)).collect();
    Ok((object, DetailTable::of_lines(lines)))
}

/// Returns the table of the labels in `configuration`, the configuration of a container or of an image, sorted by name.
pub(crate) fn labels_table(configuration: Option<&Map<String, Value>>) -> DetailTable {
    let labels = configuration.and_then(|fields| fields.get("Labels")).and_then(Value::as_object);
    let mut rows: Vec<Vec<String>> = labels
        .into_iter()
        .flatten()
        .filter_map(|(name, value)| value.as_str().map(|text| vec![clean_line(name, LINE_LIMIT), clean_line(text, LINE_LIMIT)]))
        .collect();
    rows.sort();
    DetailTable::of_first(rows)
}

/// Returns the row of the environment variable `variable`, written as `name=value`. One without `=` is a name without a value.
fn variable_row(variable: &str) -> Vec<String> {
    let (name, value) = variable.split_once('=').unwrap_or((variable, ""));
    vec![clean_line(name, LINE_LIMIT), clean_line(value, LINE_LIMIT)]
}

/// Returns the rows of `port_map`, which names each port of the container as `port/protocol` with the list of what it is mapped to: a row for each mapping,
/// and one row for a port that is mapped to nothing.
fn port_rows(port_map: &Map<String, Value>) -> Vec<Vec<String>> {
    let mut ports: Vec<(u32, String, String, &Value)> = port_map
        .iter()
        .map(|(key, mappings)| {
            let (port, protocol) = key.split_once('/').unwrap_or((key, ""));
            (port.parse().unwrap_or(u32::MAX), clean_line(port, LINE_LIMIT), clean_line(protocol, LINE_LIMIT), mappings)
        })
        .collect();
    ports.sort_by(|left, right| (left.0, &left.1, &left.2).cmp(&(right.0, &right.1, &right.2)));
    let mut rows = Vec::new();
    for (_, port, protocol, mappings) in ports {
        let mapped: Vec<&Map<String, Value>> = mappings.as_array().into_iter().flatten().filter_map(Value::as_object).collect();
        if mapped.is_empty() {
            rows.push(vec![port, String::new(), String::new(), protocol]);
            continue;
        }
        for mapping in mapped {
            let cell = |name: &str| text_of(mapping, &[name]).map(|text| clean_line(text, LINE_LIMIT)).unwrap_or_default();
            rows.push(vec![port.clone(), cell("HostPort"), cell("HostIp"), protocol.clone()]);
        }
    }
    rows
}

/// Returns the row of the mount `mount`: its type with a capital first letter, the volume's name or else the source path, the destination, whether it can be
/// written to, and the driver.
fn mount_row(mount: &Map<String, Value>) -> Vec<String> {
    let cell = |name: &str| text_of(mount, &[name]).map(|text| clean_line(text, LINE_LIMIT)).unwrap_or_default();
    let kind = cell("Type");
    let mut letters = kind.chars();
    let capitalized: String = letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default();
    let source = Some(cell("Name")).filter(|name| !name.is_empty()).unwrap_or_else(|| cell("Source"));
    let permissions = match mount.get("RW").and_then(Value::as_bool) {
        Some(true) => "Read write",
        Some(false) => "Read only",
        None => "",
    };
    vec![capitalized, source, cell("Destination"), permissions.to_owned(), cell("Driver")]
}

#[cfg(test)]
#[path = "../tests/unit/container_description.rs"]
mod tests;
