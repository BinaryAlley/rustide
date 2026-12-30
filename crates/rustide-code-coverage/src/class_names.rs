//! What the classes and methods of the results are called in the window (COVERAGE-059, COVERAGE-070).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// Which part of the namespace stands before the name of a class (COVERAGE-059).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum NamespaceDisplay {
    /// All of it.
    Always,
    /// Nothing.
    Never,
    /// All of it, but nothing while the classes are grouped by namespace.
    NotWhileGrouped,
    /// What the group around the class does not show already.
    WithoutGroup,
}

/// Returns the name of `class`, as the results have it, with its namespace, and with a dot before a class inside another one.
pub(crate) fn full_name(class: &str) -> String {
    class.replace('/', ".")
}

/// Returns the first `level` parts of `namespace`, or all of it when it has fewer.
pub(crate) fn cut_namespace(namespace: &str, level: usize) -> &str {
    namespace.match_indices('.').nth(level.saturating_sub(1)).and_then(|(end, _)| namespace.get(..end)).unwrap_or(namespace)
}

/// Returns how many parts `namespace` has.
pub(crate) fn part_count(namespace: &str) -> usize {
    if namespace.is_empty() { 0 } else { namespace.split('.').count() }
}

/// Returns what the classes `classes` of one group are called, in their order. Each comes with its namespace. `group` is the namespace that the group shows,
/// or `None` while the classes are not grouped by it. Classes that would have the same name show as much of their namespaces as tells them apart.
pub(crate) fn shown_names(classes: &[(&str, &str)], display: NamespaceDisplay, group: Option<&str>) -> Vec<String> {
    let all = |kept: usize| classes.iter().map(|(class, namespace)| with_namespace_parts(class, namespace, kept)).collect::<Vec<String>>();
    let mut names = match (display, group) {
        (NamespaceDisplay::Always, _) | (NamespaceDisplay::NotWhileGrouped | NamespaceDisplay::WithoutGroup, None) => return all(usize::MAX),
        (NamespaceDisplay::WithoutGroup, Some(shown)) => {
            let rest = |(class, namespace): &(&str, &str)| with_namespace_parts(class, namespace, part_count(namespace).saturating_sub(part_count(shown)));
            return classes.iter().map(rest).collect();
        }
        (NamespaceDisplay::Never, _) | (NamespaceDisplay::NotWhileGrouped, Some(_)) => all(0),
    };
    tell_apart(classes, &mut names);
    names
}

/// Returns the name of the method that somebody wrote in the source, for the member `written` of the results, such as
/// `System.Void Shop.Core.Cart::Add(System.Int32)`. What the compiler has made of a method, a lambda expression or a local function is named after it.
pub(crate) fn method_name(written: &str) -> String {
    let (before, method) = written.split_once("::").unwrap_or(("", written));
    let class = before.rsplit('/').next().unwrap_or_default();
    // A class that the compiler has made for an asynchronous method or an iterator has the method's name, and the code is in a method of its own.
    let made = if method.starts_with('<') { method } else { class };
    let Some(inside) = made.strip_prefix('<') else { return method.to_owned() };
    let inside = inside.trim_start_matches('<');
    let Some((origin, kind)) = inside.split_once('>').filter(|(origin, _)| !origin.is_empty()) else { return method.to_owned() };
    if let Some(local) = kind.strip_prefix("g__") {
        let name = local.split('|').next().unwrap_or(local);
        return format!("{name} (local function in {origin})");
    }
    if kind.starts_with("b__") { format!("{origin} (lambda expression)") } else { origin.to_owned() }
}

/// Returns `class` with the last `kept` parts of `namespace` before its own name.
fn with_namespace_parts(class: &str, namespace: &str, kept: usize) -> String {
    let own = if namespace.is_empty() { class } else { class.get(namespace.len().saturating_add(1)..).unwrap_or(class) };
    let left_out = part_count(namespace).saturating_sub(kept);
    let rest = if left_out == 0 { namespace } else { namespace.splitn(left_out.saturating_add(1), '.').nth(left_out).unwrap_or_default() };
    let own = full_name(own);
    if rest.is_empty() { own } else { format!("{rest}.{own}") }
}

/// Gives those of `names` that several of `classes` share more of their namespaces, until they differ or nothing is left to show.
fn tell_apart(classes: &[(&str, &str)], names: &mut [String]) {
    let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
    for (place, name) in names.iter().enumerate() {
        by_name.entry(name.clone()).or_default().push(place);
    }
    for places in by_name.into_values().filter(|places| places.len() > 1) {
        let known: Vec<(usize, (&str, &str))> = places.iter().filter_map(|place| Some((*place, *classes.get(*place)?))).collect();
        let deepest = known.iter().map(|(_, (_, namespace))| part_count(namespace)).max().unwrap_or(0);
        for kept in 1..=deepest {
            let longer: Vec<String> = known.iter().map(|(_, (class, namespace))| with_namespace_parts(class, namespace, kept)).collect();
            let mut sorted: Vec<&String> = longer.iter().collect();
            sorted.sort_unstable();
            sorted.dedup();
            if sorted.len() < longer.len() && kept < deepest {
                continue;
            }
            for ((place, _), name) in known.iter().zip(longer) {
                if let Some(shown) = names.get_mut(*place) {
                    *shown = name;
                }
            }
            break;
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/class_names.rs"]
mod tests;
