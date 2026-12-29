//! The [`ProjectConfigurations`] type: the configurations and platforms that a project file names.

use std::{fs, mem, path::Path};

use quick_xml::{
    Reader, XmlVersion,
    events::{BytesStart, Event},
};

use crate::ConfigurationRenames;

/// The configurations and platforms that a project file names, in its order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectConfigurations {
    /// The project's configurations.
    configurations: Vec<String>,
    /// The project's platforms.
    platforms: Vec<String>,
    /// Which of them were called otherwise in the file.
    renames: ConfigurationRenames,
}

impl Default for ProjectConfigurations {
    /// The names a project has when its file names none: `Debug` and `Release`, and `AnyCPU`.
    fn default() -> Self {
        Self::new(vec!["Debug".to_owned(), "Release".to_owned()], vec!["AnyCPU".to_owned()])
    }
}

impl ProjectConfigurations {
    /// Reads the configurations and platforms of the project file at `path`. A file that cannot be read or makes no sense has the default names.
    pub fn read(path: &Path) -> Self {
        match fs::read_to_string(path) {
            Ok(text) => match Self::parse(&text) {
                Ok(configurations) => configurations,
                Err(reason) => {
                    tracing::debug!(path = %path.display(), reason, "the project's configurations could not be read, so the default names are used");
                    Self::default()
                }
            },
            Err(error) => {
                tracing::debug!(path = %path.display(), %error, "the project's configurations could not be read, so the default names are used");
                Self::default()
            }
        }
    }

    /// Parses the configurations and platforms from the project file `text`.
    ///
    /// # Errors
    ///
    /// Returns why the text is not a project file that can be read.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut reader = Reader::from_str(text);
        let mut seen_property: Option<String> = None;
        let mut property_text = String::new();
        let mut configurations: Vec<String> = Vec::new();
        let mut platforms: Vec<String> = Vec::new();
        let mut lists_configurations = false;
        loop {
            let event = reader.read_event().map_err(|error| format!("at byte {}: {error}", reader.error_position()))?;
            match event {
                Event::Start(element) => {
                    if element.name().as_ref() == b"PropertyGroup" {
                        read_condition(&element, &mut configurations, &mut platforms)?;
                    }
                    seen_property = property_name(&element);
                    property_text.clear();
                }
                Event::Empty(element) => {
                    if element.name().as_ref() == b"PropertyGroup" {
                        read_condition(&element, &mut configurations, &mut platforms)?;
                    }
                    seen_property = None;
                    property_text.clear();
                }
                Event::Text(chunk) => property_text.push_str(&String::from_utf8_lossy(&chunk.into_inner())),
                Event::CData(chunk) => property_text.push_str(&String::from_utf8_lossy(&chunk.into_inner())),
                Event::End(element) => {
                    if let Some(property) = seen_property.take()
                        && element.name().as_ref() == property.as_bytes()
                    {
                        let target = match property.as_str() {
                            "Configurations" => Some(&mut configurations),
                            "Platforms" => Some(&mut platforms),
                            _ => None,
                        };
                        if let Some(target) = target {
                            extend_unique(target, &property_text);
                        }
                        lists_configurations |= property == "Configurations";
                    }
                    property_text.clear();
                }
                Event::Eof => break,
                Event::Comment(_) | Event::Decl(_) | Event::PI(_) | Event::DocType(_) | Event::GeneralRef(_) => {}
            }
        }
        let defaults = Self::default();
        if !lists_configurations {
            // A condition says something about one configuration, and takes none of the usual ones away.
            let conditioned = mem::replace(&mut configurations, defaults.configurations);
            for name in &conditioned {
                extend_unique(&mut configurations, name);
            }
        }
        Ok(Self::new(configurations, if platforms.is_empty() { defaults.platforms } else { platforms }))
    }

    /// Creates configurations from the names `configurations` and `platforms`, as a project file lists them.
    pub fn new(configurations: Vec<String>, platforms: Vec<String>) -> Self {
        Self { configurations, platforms, renames: ConfigurationRenames::default() }
    }

    /// Returns the same configurations and platforms, of which `renames` tells what the file calls them.
    #[must_use]
    pub fn with_renames(self, renames: ConfigurationRenames) -> Self {
        Self { renames, ..self }
    }

    /// Returns which of the names were changed since the file was read or written last (BUILDCONFIG-055).
    pub const fn renames(&self) -> &ConfigurationRenames {
        &self.renames
    }

    /// Returns the project's configurations.
    pub fn configurations(&self) -> &[String] {
        &self.configurations
    }

    /// Returns the project's platforms.
    pub fn platforms(&self) -> &[String] {
        &self.platforms
    }

    /// Returns the pair that the project at `configuration` and `platform` most nearly names (BUILDCONFIG-023): both names if it has them, otherwise a pair
    /// whose configuration name matches whatever its platform, otherwise its first pair.
    pub fn resolve(&self, configuration: &str, platform: &str) -> (String, String) {
        let first_configuration = self.configurations.first().cloned().unwrap_or_else(|| "Debug".to_owned());
        let first_platform = self.platforms.first().cloned().unwrap_or_else(|| "AnyCPU".to_owned());
        let exact_platform = self.platforms.iter().find(|known| is_same_platform(known, platform)).cloned();
        let named_configuration = self.configurations.iter().find(|known| known.eq_ignore_ascii_case(configuration)).cloned();
        match (named_configuration, exact_platform) {
            (Some(matched_configuration), Some(matched_platform)) => (matched_configuration, matched_platform),
            (Some(matched_configuration), None) => (matched_configuration, first_platform),
            (None, _) => (first_configuration, first_platform),
        }
    }
}

/// Returns whether `first` and `second` name the same platform. Solutions write "Any CPU" for what projects call `AnyCPU`.
fn is_same_platform(first: &str, second: &str) -> bool {
    let is_any = |name: &str| name.eq_ignore_ascii_case("AnyCPU") || name.eq_ignore_ascii_case("Any CPU");
    first.eq_ignore_ascii_case(second) || (is_any(first) && is_any(second))
}

/// Returns the property name of `element`, when it is one of the two properties that name the project's configurations or platforms.
fn property_name(element: &BytesStart<'_>) -> Option<String> {
    let name = element.name();
    let local = name.as_ref();
    let local = local.rsplit(|byte| *byte == b':').next().unwrap_or(local);
    let text = String::from_utf8_lossy(local);
    let is_wanted = text.eq_ignore_ascii_case("Configurations") || text.eq_ignore_ascii_case("Platforms");
    is_wanted.then(|| if text.eq_ignore_ascii_case("Configurations") { "Configurations".to_owned() } else { "Platforms".to_owned() })
}

/// Splits `text` by semicolons and adds each trimmed, non-empty name that is not there yet to `names`.
fn extend_unique(names: &mut Vec<String>, text: &str) {
    for name in text.split(';').map(str::trim).filter(|name| !name.is_empty()) {
        if !names.iter().any(|known| known.eq_ignore_ascii_case(name)) {
            names.push(name.to_owned());
        }
    }
}

/// Reads a `Condition` attribute of a `PropertyGroup` element that names a configuration and platform, such as
/// `'$(Configuration)|$(Platform)'=='Debug|AnyCPU'`.
fn read_condition(element: &BytesStart<'_>, configurations: &mut Vec<String>, platforms: &mut Vec<String>) -> Result<(), String> {
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|error| error.to_string())?;
        if attribute.key.as_ref() != b"Condition" {
            continue;
        }
        let value = attribute.normalized_value(XmlVersion::Implicit1_0).map_err(|error| error.to_string())?;
        if let Some((configuration, platform)) = conditioned_pair(&value) {
            extend_unique(configurations, &configuration);
            extend_unique(platforms, &platform);
        }
    }
    Ok(())
}

/// Returns the configuration and platform named by a condition of the form `'$(Configuration)|$(Platform)'=='Debug|AnyCPU'`.
fn conditioned_pair(condition: &str) -> Option<(String, String)> {
    let (left, right) = condition.split_once("==")?;
    let left = left.trim().trim_matches('\'').trim();
    let is_pair = left.eq_ignore_ascii_case("$(Configuration)|$(Platform)") || left.eq_ignore_ascii_case("'$(Configuration)|$(Platform)'");
    if !is_pair {
        return None;
    }
    let right = right.trim().trim_matches('\'');
    let (configuration, platform) = right.split_once('|')?;
    Some((configuration.trim().to_owned(), platform.trim().to_owned()))
}

#[cfg(test)]
#[path = "../tests/unit/project_configurations.rs"]
mod tests;
