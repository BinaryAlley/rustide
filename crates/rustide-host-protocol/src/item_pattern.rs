//! The [`ItemPattern`] type.

/// What decides by itself which files of a project's folder are items of one type: a file is, when one of `includes` matches its path and none of `excludes`
/// does. A new file that a pattern takes is in the project without a change to the project file.
///
/// Every pattern is written as the project file or its SDK writes it, with the variables filled in: relative to the folder of the project file or absolute,
/// with either separator, several of them in a row counting as one. `?` stands for one character of a name, `*` for any number of them, and `**` for any number
/// of folders. Letter case makes no difference. An empty pattern matches nothing.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ItemPattern {
    /// The type of the items, such as `Compile`.
    pub item_type: String,
    /// The patterns that take a file in.
    pub includes: Vec<String>,
    /// The patterns that leave a file out that `includes` take in.
    pub excludes: Vec<String>,
}

#[cfg(test)]
#[path = "../tests/unit/item_pattern.rs"]
mod tests;
