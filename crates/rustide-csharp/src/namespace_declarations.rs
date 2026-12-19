//! The [`NamespaceDeclarations`] type, and the setting that holds the user's choice.

use rustide_user_interface::Setting;

/// How the namespace of a new C# file is written (OPTCSHARP-005, FILEOP-029).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum NamespaceDeclarations {
    /// `namespace Sample;`, which counts for the whole file.
    #[default]
    FileScoped,
    /// `namespace Sample` with braces around everything in it.
    BlockScoped,
}

/// How the namespace of a new C# file is written.
pub(crate) const NAMESPACE_DECLARATIONS: Setting<NamespaceDeclarations> = Setting {
    name: "csharp.namespace-declarations",
    default: NamespaceDeclarations::FileScoped,
    description: "How the namespace of a new C# file is written: file-scoped, for the whole file and without braces, or block-scoped, with braces around everything in it. A project below C# 10 gets braces in any case.",
};

#[cfg(test)]
#[path = "../tests/unit/namespace_declarations.rs"]
mod tests;
