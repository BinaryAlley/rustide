//! The rows of the category Package (PROJPROP-042), which are part of [`crate::property_table::CATEGORIES`].

use crate::{
    package_license::{LICENSE_CHOICES, LICENSE_EXPRESSION, LICENSE_FILE, LicenseKind},
    packed_file::PackedKind,
    property_row::{BrowsedKind, PropertyRow, RowChoice, RowCondition, RowControl, RowSource, RowVariation},
    property_table::TRUE_OR_FALSE,
};

/// What the public documentation says about the properties of a package.
const PACK_PAGE: &str = "https://learn.microsoft.com/en-us/nuget/reference/msbuild-targets#pack-target";

/// What the package says about itself (Package, General).
pub(crate) const PACKAGE_ROWS: [PropertyRow; 21] = [
    PropertyRow::of_property(
        "package-on-build",
        "Generate NuGet package on build",
        "GeneratePackageOnBuild",
        TRUE_OR_FALSE,
        "Let every build also make a package of the result, for other solutions to use.",
    ),
    PropertyRow::of_property(
        "package-id",
        "Package ID",
        "PackageId",
        RowControl::Text,
        "The name under which the package is found. No other package of the same source may have it.",
    )
    .documented_at(PACK_PAGE),
    PropertyRow::of_property("title", "Title", "Title", RowControl::Text, "A name for people to read, where the package is shown."),
    PropertyRow::of_property(
        "package-version",
        "Package Version",
        "Version",
        RowControl::Text,
        "The version, such as 1.2.3, or 1.2.3-beta for one to try out.",
    )
    .documented_at("https://learn.microsoft.com/en-us/nuget/concepts/package-versioning"),
    PropertyRow::of_property("authors", "Authors", "Authors", RowControl::Text, "Who wrote it, separated by commas.").documented_at(PACK_PAGE),
    PropertyRow::of_property("company", "Company", "Company", RowControl::Text, "The company, which the result carries too."),
    PropertyRow::of_property("product", "Product", "Product", RowControl::Text, "The product that it is a part of, which the result carries too."),
    PropertyRow::of_property("package-description", "Description", "Description", RowControl::SeveralLines, "What the package is for.")
        .documented_at(PACK_PAGE),
    PropertyRow::of_property("copyright", "Copyright", "Copyright", RowControl::Text, "Who holds the rights to it.").documented_at(PACK_PAGE),
    PropertyRow::of_property("project-url", "Project URL", "PackageProjectUrl", RowControl::Text, "The page on the web about the project.")
        .documented_at(PACK_PAGE),
    PropertyRow::of_property(
        "package-icon",
        "Package icon",
        "PackageIcon",
        RowControl::Browse(BrowsedKind::Packed(PackedKind::ICON)),
        "The picture of the package: a .png or .jpg file in the folder of the project, best 128 by 128 pixels. It goes into the package.",
    )
    .varying(RowVariation::Never)
    .documented_at("https://learn.microsoft.com/en-us/nuget/reference/msbuild-targets#packageicon"),
    PropertyRow::of_property(
        "package-readme",
        "README",
        "PackageReadmeFile",
        RowControl::Browse(BrowsedKind::Packed(PackedKind::README)),
        "The .md file in the folder of the project that introduces the package. It goes into the package.",
    )
    .varying(RowVariation::Never)
    .documented_at("https://learn.microsoft.com/en-us/nuget/reference/msbuild-targets#packagereadmefile"),
    PropertyRow::of_property("repository-url", "Repository URL", "RepositoryUrl", RowControl::Text, "Where the code of the package is kept.")
        .documented_at(PACK_PAGE),
    PropertyRow::of_property("repository-type", "Repository type", "RepositoryType", RowControl::Text, "What kind of place that is, such as git.")
        .documented_at(PACK_PAGE),
    PropertyRow::of_property("package-tags", "Tags", "PackageTags", RowControl::Text, "Words by which the package is found, separated by semicolons.")
        .documented_at(PACK_PAGE),
    PropertyRow::of_property("release-notes", "Release notes", "PackageReleaseNotes", RowControl::SeveralLines, "What is new in this version.")
        .documented_at(PACK_PAGE),
    PropertyRow::of_property(
        "pack-as-tool",
        "Pack as a .NET tool",
        "PackAsTool",
        TRUE_OR_FALSE,
        "Make a package that installs the program as a command, with dotnet tool install.",
    )
    .documented_at("https://learn.microsoft.com/en-us/dotnet/core/tools/global-tools-how-to-create"),
    PropertyRow::of_property(
        "package-output-path",
        "Package Output Path",
        "PackageOutputPath",
        RowControl::Text,
        "The folder in which the finished package is put.",
    ),
    PropertyRow::of_property(
        "neutral-language",
        "Assembly neutral language",
        "NeutralLanguage",
        RowControl::List(&LANGUAGES),
        "The language of the texts that the result itself has, for which no translation is looked for.",
    ),
    PropertyRow::of_property(
        "assembly-version",
        "Assembly version",
        "AssemblyVersion",
        RowControl::Text,
        "The version by which other programs refer to the result: four numbers with dots between them.",
    ),
    PropertyRow::of_property(
        "file-version",
        "File version",
        "FileVersion",
        RowControl::Text,
        "The version that the operating system shows for the file: four numbers with dots between them.",
    ),
];

/// Under which license the package is (Package, License).
pub(crate) const LICENSE_ROWS: [PropertyRow; 3] = [
    PropertyRow::of_property(
        "package-license",
        "Package License",
        LICENSE_EXPRESSION,
        RowControl::List(&LICENSE_CHOICES),
        "How the package says what others may do with it.",
    )
    .with_source(RowSource::License)
    .varying(RowVariation::Never)
    .when_empty(LicenseKind::None.value()),
    PropertyRow::of_property(
        "license-expression",
        "License expression",
        LICENSE_EXPRESSION,
        RowControl::Text,
        "The identifier of the license in the SPDX list, such as MIT, or several with AND, OR and WITH between them.",
    )
    .varying(RowVariation::Never)
    .shown_when(RowCondition::License(LicenseKind::Expression))
    .documented_at("https://learn.microsoft.com/en-us/nuget/reference/msbuild-targets#packing-a-license-expression-or-a-license-file"),
    PropertyRow::of_property(
        "license-file",
        "License file",
        LICENSE_FILE,
        RowControl::Browse(BrowsedKind::Packed(PackedKind::LICENSE)),
        "The .txt or .md file in the folder of the project with the text of the license. It goes into the package.",
    )
    .varying(RowVariation::Never)
    .shown_when(RowCondition::License(LicenseKind::File))
    .documented_at("https://learn.microsoft.com/en-us/nuget/reference/msbuild-targets#packing-a-license-expression-or-a-license-file"),
];

/// What helps to debug into the package (Package, Symbols).
pub(crate) const SYMBOL_ROWS: [PropertyRow; 1] = [PropertyRow::of_property(
    "symbol-package",
    "Produce a symbol package",
    "IncludeSymbols",
    TRUE_OR_FALSE,
    "Also make a package with what a debugger needs to go into the code of this one.",
)];

/// The languages, by their names in English. One that is missing can stand in the project file and is kept (PROJPROP-044).
const LANGUAGES: [RowChoice; 33] = [
    RowChoice { value: "", label: "(None)" },
    RowChoice { value: "ar", label: "Arabic" },
    RowChoice { value: "bg", label: "Bulgarian" },
    RowChoice { value: "zh-Hans", label: "Chinese (Simplified)" },
    RowChoice { value: "zh-Hant", label: "Chinese (Traditional)" },
    RowChoice { value: "hr", label: "Croatian" },
    RowChoice { value: "cs", label: "Czech" },
    RowChoice { value: "da", label: "Danish" },
    RowChoice { value: "nl", label: "Dutch" },
    RowChoice { value: "en", label: "English" },
    RowChoice { value: "en-GB", label: "English (United Kingdom)" },
    RowChoice { value: "en-US", label: "English (United States)" },
    RowChoice { value: "et", label: "Estonian" },
    RowChoice { value: "fi", label: "Finnish" },
    RowChoice { value: "fr", label: "French" },
    RowChoice { value: "de", label: "German" },
    RowChoice { value: "el", label: "Greek" },
    RowChoice { value: "he", label: "Hebrew" },
    RowChoice { value: "hi", label: "Hindi" },
    RowChoice { value: "hu", label: "Hungarian" },
    RowChoice { value: "it", label: "Italian" },
    RowChoice { value: "ja", label: "Japanese" },
    RowChoice { value: "ko", label: "Korean" },
    RowChoice { value: "nb", label: "Norwegian" },
    RowChoice { value: "pl", label: "Polish" },
    RowChoice { value: "pt", label: "Portuguese" },
    RowChoice { value: "pt-BR", label: "Portuguese (Brazil)" },
    RowChoice { value: "ro", label: "Romanian" },
    RowChoice { value: "ru", label: "Russian" },
    RowChoice { value: "es", label: "Spanish" },
    RowChoice { value: "sv", label: "Swedish" },
    RowChoice { value: "tr", label: "Turkish" },
    RowChoice { value: "uk", label: "Ukrainian" },
];
