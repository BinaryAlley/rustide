//! The [`ProjectKindOption`] type.

/// Something that can be chosen when a project of a kind is created, besides its framework (NEWPROJ-082).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectKindOption {
    /// Names the option in a [`crate::CreateProjectRequest`].
    pub name: String,
    /// What the dialog shows, without the mark for an access key. It is never empty.
    pub display_name: String,
    /// What the option does.
    pub description: Option<String>,
    /// What values it can have.
    #[serde(rename = "type")]
    pub option_type: ProjectKindOptionType,
    /// Its value when a request does not name it: `true` or `false` for a yes or no.
    pub default_value: Option<String>,
    /// Whether the kind demands a value in the request, also when there is a default.
    pub is_required: bool,
    /// With which values of other options it has an effect, or `None` when it always has.
    pub usable_with: Option<ProjectKindOptionUse>,
}

/// What values a [`ProjectKindOption`] can have. In a request each value is a text.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum ProjectKindOptionType {
    /// One of several values.
    Choice {
        /// The values, in the kind's order.
        choices: Vec<ProjectKindOptionChoice>,
    },
    /// `true` or `false`.
    YesNo,
    /// Any text.
    Text,
    /// A number. Which ones the kind takes shows when the project is created.
    Number,
}

/// One value of a [`ProjectKindOptionType::Choice`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectKindOptionChoice {
    /// What names it in a request.
    pub value: String,
    /// What the dialog shows. It is never empty.
    pub display_name: String,
    /// What it means.
    pub description: Option<String>,
}

/// With which values of other options a [`ProjectKindOption`] has an effect: exactly while the values of `option_names` are one of `value_combinations`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectKindOptionUse {
    /// The names of the other options. `Framework` is the chosen framework.
    pub option_names: Vec<String>,
    /// The combinations, each with one value for each of `option_names`, in their order.
    pub value_combinations: Vec<Vec<String>>,
}

#[cfg(test)]
#[path = "../tests/unit/project_kind_option.rs"]
mod tests;
