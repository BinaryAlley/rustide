//! [`CATEGORIES`]: the rows of the page, in their order (PROJPROP-040 to PROJPROP-042). A new row is one more entry here.

use rustide_workspace::BuildEvent;

use crate::{
    package_rows::{LICENSE_ROWS, PACKAGE_ROWS, SYMBOL_ROWS},
    property_row::{BrowsedKind, FrameworkPart, PropertyCategory, PropertyRow, PropertySection, RowChoice, RowCondition, RowControl, RowSource, RowVariation},
    using_change::USINGS_ROW,
};

/// A check box that writes `true` or `false` (PROJPROP-032).
pub(crate) const TRUE_OR_FALSE: RowControl = RowControl::Check { on: "true", off: "false" };

/// Every row of the page with its place.
pub(crate) const CATEGORIES: [PropertyCategory; 4] = [
    PropertyCategory {
        name: "Application",
        sections: &[PropertySection { name: "General", rows: &APPLICATION_ROWS }, PropertySection { name: "Win32 Resources", rows: &RESOURCE_ROWS }],
    },
    PropertyCategory { name: "Global Usings", sections: &[PropertySection { name: "General", rows: &USING_ROWS }] },
    PropertyCategory {
        name: "Build",
        sections: &[
            PropertySection { name: "General", rows: &BUILD_ROWS },
            PropertySection { name: "Errors and warnings", rows: &WARNING_ROWS },
            PropertySection { name: "Output", rows: &OUTPUT_ROWS },
            PropertySection { name: "Events", rows: &EVENT_ROWS },
        ],
    },
    PropertyCategory {
        name: "Package",
        sections: &[
            PropertySection { name: "General", rows: &PACKAGE_ROWS },
            PropertySection { name: "License", rows: &LICENSE_ROWS },
            PropertySection { name: "Symbols", rows: &SYMBOL_ROWS },
        ],
    },
];

/// Returns every row with its category and its section, in order.
pub(crate) fn all_rows() -> impl Iterator<Item = (&'static PropertyCategory, &'static PropertySection, &'static PropertyRow)> {
    CATEGORIES.iter().flat_map(|category| category.sections.iter().flat_map(move |section| section.rows.iter().map(move |row| (category, section, row))))
}

/// Returns the row that `name` means: its identifier, its name or the MSBuild property behind it, whatever the capitals.
pub(crate) fn find_row(name: &str) -> Option<&'static PropertyRow> {
    let is_meant = |known: &str| known.eq_ignore_ascii_case(name);
    let mut rows = all_rows().map(|(.., row)| row);
    rows.find(|row| is_meant(row.id) || is_meant(row.name)).or_else(|| all_rows().map(|(.., row)| row).find(|row| row.property().is_some_and(is_meant)))
}

/// What is built (Application, General).
const APPLICATION_ROWS: [PropertyRow; 8] = [
    PropertyRow::of_property(
        "output-type",
        "Output type",
        "OutputType",
        RowControl::List(&OUTPUT_TYPES),
        "What a build makes of the project: a program with a console, one without, or a library for other projects.",
    )
    .varying(RowVariation::Never)
    .when_empty("Library"),
    PropertyRow::of_property(
        "target-framework",
        "Target framework",
        "TargetFramework",
        RowControl::List(&FRAMEWORKS),
        "The version of .NET that the project is written for. It needs this version or a later one to run.",
    )
    .with_source(RowSource::Framework(FrameworkPart::Version))
    .varying(RowVariation::Never)
    .documented_at("https://learn.microsoft.com/en-us/dotnet/standard/frameworks"),
    PropertyRow::of_property(
        "target-system",
        "Target OS",
        "TargetFramework",
        RowControl::List(&SYSTEMS),
        "The operating system whose own functions the project calls. Without one it runs wherever .NET does.",
    )
    .with_source(RowSource::Framework(FrameworkPart::System))
    .varying(RowVariation::Never),
    PropertyRow::of_property(
        "target-system-version",
        "Target OS version",
        "TargetFramework",
        RowControl::List(&SYSTEM_VERSIONS),
        "The version of the operating system whose functions the compiler offers.",
    )
    .with_source(RowSource::Framework(FrameworkPart::SystemVersion))
    .varying(RowVariation::Never)
    .shown_when(RowCondition::WindowsChosen),
    PropertyRow::of_property(
        "supported-system-version",
        "Supported OS version",
        "SupportedOSPlatformVersion",
        RowControl::List(&SYSTEM_VERSIONS),
        "The oldest version of the operating system on which the project is meant to run.",
    )
    .varying(RowVariation::Never)
    .shown_when(RowCondition::WindowsChosen),
    PropertyRow::of_property(
        "startup-object",
        "Startup object",
        "StartupObject",
        RowControl::StartupObjects,
        "The type whose Main method starts the program. It has to be chosen only when several types have one.",
    )
    .varying(RowVariation::Never)
    .shown_when(RowCondition::Program),
    PropertyRow::of_property(
        "assembly-name",
        "Assembly name",
        "AssemblyName",
        RowControl::Text,
        "The name of the file that a build makes, without its ending.",
    )
    .varying(RowVariation::Never),
    PropertyRow::of_property(
        "default-namespace",
        "Default namespace",
        "RootNamespace",
        RowControl::Text,
        "The namespace with which new files of the project begin, and under which its resources are found.",
    )
    .varying(RowVariation::Never),
];

/// What the program file carries (Application, Win32 Resources).
const RESOURCE_ROWS: [PropertyRow; 1] = [PropertyRow::of_property(
    "icon",
    "Icon",
    "ApplicationIcon",
    RowControl::Browse(BrowsedKind::File),
    "The .ico file with the picture that Windows shows for the program.",
)];

/// Which namespaces every file knows (Global Usings).
const USING_ROWS: [PropertyRow; 2] = [
    PropertyRow::of_property(
        "implicit-usings",
        "Implicit global usings",
        "ImplicitUsings",
        RowControl::Check { on: "enable", off: "disable" },
        "Let every file use the namespaces that this kind of project needs most, without naming them.",
    )
    .varying(RowVariation::Never),
    PropertyRow::of_property(
        USINGS_ROW,
        "Global usings",
        "Using",
        RowControl::Usings,
        "The namespaces and types that every file of the project knows without naming them.",
    )
    .with_source(RowSource::Usings)
    .varying(RowVariation::Never),
];

/// How the code is compiled (Build, General).
const BUILD_ROWS: [PropertyRow; 7] = [
    PropertyRow::of_property(
        "conditional-symbols",
        "Conditional compilation symbols",
        "DefineConstants",
        RowControl::Symbols,
        "The names for which #if turns code on, beside those that .NET and the configuration define. Semicolons separate them.",
    )
    .varying(RowVariation::ByConfiguration),
    PropertyRow::of_property(
        "platform-target",
        "Platform target",
        "PlatformTarget",
        RowControl::List(&PLATFORM_TARGETS),
        "The kind of processor on which the result runs.",
    )
    .when_empty("AnyCPU"),
    PropertyRow::of_property(
        "nullable",
        "Nullable",
        "Nullable",
        RowControl::List(&NULLABLE_CHOICES),
        "Whether the compiler tells references that can be null from others, and warns where null is not expected.",
    )
    .when_empty("disable")
    .documented_at("https://learn.microsoft.com/en-us/dotnet/csharp/nullable-references"),
    PropertyRow::of_property(
        "generate-assembly-info",
        "Generate assembly info",
        "GenerateAssemblyInfo",
        TRUE_OR_FALSE,
        "Put what the project file says about the version, the company and the product into the result.",
    ),
    PropertyRow::of_property("unsafe-code", "Unsafe code", "AllowUnsafeBlocks", TRUE_OR_FALSE, "Allow code marked with unsafe, which works with pointers."),
    PropertyRow::of_property("optimize-code", "Optimize code", "Optimize", TRUE_OR_FALSE, "Make the result faster and smaller. It is harder to debug then.")
        .varying(RowVariation::ByConfiguration),
    PropertyRow::of_property(
        "debug-symbols",
        "Debug symbols",
        "DebugType",
        RowControl::List(&DEBUG_SYMBOLS),
        "Whether a build also makes what a debugger needs to find the lines of the code, and where it goes.",
    ),
];

/// What the compiler complains about (Build, Errors and warnings).
const WARNING_ROWS: [PropertyRow; 4] = [
    PropertyRow::of_property(
        "warning-level",
        "Warning level",
        "WarningLevel",
        RowControl::List(&WARNING_LEVELS),
        "How strict the compiler is. A higher level has all warnings of those below it.",
    )
    .documented_at("https://learn.microsoft.com/en-us/dotnet/csharp/language-reference/compiler-options/errors-warnings"),
    PropertyRow::of_property(
        "suppressed-warnings",
        "Suppress specific warnings",
        "NoWarn",
        RowControl::Text,
        "The numbers of the warnings that are not reported, separated by semicolons.",
    ),
    PropertyRow::of_property("warnings-as-errors", "Treat warnings as errors", "TreatWarningsAsErrors", TRUE_OR_FALSE, "Let a build fail on every warning."),
    PropertyRow::of_property(
        "specific-warnings-as-errors",
        "Treat specific warnings as errors",
        "WarningsAsErrors",
        RowControl::Text,
        "The numbers of the warnings on which a build fails, separated by semicolons.",
    ),
];

/// What a build writes (Build, Output).
const OUTPUT_ROWS: [PropertyRow; 4] = [
    PropertyRow::of_property(
        "base-output-path",
        "Base output path",
        "BaseOutputPath",
        RowControl::Browse(BrowsedKind::Folder),
        "The folder in which a build makes one folder for each configuration.",
    ),
    PropertyRow::of_property(
        "reference-assembly",
        "Reference assembly",
        "ProduceReferenceAssembly",
        TRUE_OR_FALSE,
        "Also make a file with only the public parts, so that projects that use this one are built again only when those change.",
    ),
    PropertyRow::of_property(
        "documentation-file",
        "Documentation file",
        "GenerateDocumentationFile",
        TRUE_OR_FALSE,
        "Collect the documentation comments of the code in an XML file.",
    ),
    PropertyRow::of_property(
        "documentation-file-path",
        "XML documentation file path",
        "DocumentationFile",
        RowControl::Browse(BrowsedKind::File),
        "Where that file goes. When this is empty, it goes beside the result, with the same name.",
    )
    .shown_when(RowCondition::Checked("GenerateDocumentationFile")),
];

/// What runs before and after a build (Build, Events).
const EVENT_ROWS: [PropertyRow; 3] = [
    PropertyRow::of_property("pre-build-event", "Pre-build event", "PreBuildEvent", RowControl::SeveralLines, "The commands that run before each build.")
        .with_source(RowSource::Event(BuildEvent::Before))
        .varying(RowVariation::Never),
    PropertyRow::of_property("post-build-event", "Post-build event", "PostBuildEvent", RowControl::SeveralLines, "The commands that run after a build.")
        .with_source(RowSource::Event(BuildEvent::After))
        .varying(RowVariation::Never),
    PropertyRow::of_property(
        "run-post-build-event",
        "When to run the post-build event",
        "RunPostBuildEvent",
        RowControl::List(&POST_BUILD_TIMES),
        "How a build must have ended for the commands after it to run.",
    )
    .varying(RowVariation::Never)
    .when_empty("OnBuildSuccess"),
];

/// The kinds of result.
const OUTPUT_TYPES: [RowChoice; 3] = [
    RowChoice { value: "Library", label: "Class Library" },
    RowChoice { value: "Exe", label: "Console Application" },
    RowChoice { value: "WinExe", label: "Windows Application" },
];

/// The versions of .NET, the newest first.
const FRAMEWORKS: [RowChoice; 14] = [
    RowChoice { value: "net11.0", label: ".NET 11.0" },
    RowChoice { value: "net10.0", label: ".NET 10.0" },
    RowChoice { value: "net9.0", label: ".NET 9.0" },
    RowChoice { value: "net8.0", label: ".NET 8.0" },
    RowChoice { value: "net7.0", label: ".NET 7.0" },
    RowChoice { value: "net6.0", label: ".NET 6.0" },
    RowChoice { value: "net5.0", label: ".NET 5.0" },
    RowChoice { value: "netcoreapp3.1", label: ".NET Core 3.1" },
    RowChoice { value: "netcoreapp3.0", label: ".NET Core 3.0" },
    RowChoice { value: "netcoreapp2.2", label: ".NET Core 2.2" },
    RowChoice { value: "netcoreapp2.1", label: ".NET Core 2.1" },
    RowChoice { value: "netcoreapp2.0", label: ".NET Core 2.0" },
    RowChoice { value: "netcoreapp1.1", label: ".NET Core 1.1" },
    RowChoice { value: "netcoreapp1.0", label: ".NET Core 1.0" },
];

/// The operating systems.
const SYSTEMS: [RowChoice; 7] = [
    RowChoice { value: "", label: "(None)" },
    RowChoice { value: "android", label: "Android" },
    RowChoice { value: "ios", label: "iOS" },
    RowChoice { value: "maccatalyst", label: "MacCatalyst" },
    RowChoice { value: "macos", label: "macOS" },
    RowChoice { value: "tvos", label: "tvOS" },
    RowChoice { value: "windows", label: "Windows" },
];

/// The versions of Windows, for which .NET knows both a set of functions and one with later additions.
const SYSTEM_VERSIONS: [RowChoice; 17] = [
    RowChoice { value: "", label: "(Not set)" },
    RowChoice { value: "7.0", label: "7.0" },
    RowChoice { value: "8.0", label: "8.0" },
    RowChoice { value: "10.0.17763.0", label: "10.0.17763.0" },
    RowChoice { value: "10.0.17763.1", label: "10.0.17763.1" },
    RowChoice { value: "10.0.18362.0", label: "10.0.18362.0" },
    RowChoice { value: "10.0.18362.1", label: "10.0.18362.1" },
    RowChoice { value: "10.0.19041.0", label: "10.0.19041.0" },
    RowChoice { value: "10.0.19041.1", label: "10.0.19041.1" },
    RowChoice { value: "10.0.20348.0", label: "10.0.20348.0" },
    RowChoice { value: "10.0.20348.1", label: "10.0.20348.1" },
    RowChoice { value: "10.0.22000.0", label: "10.0.22000.0" },
    RowChoice { value: "10.0.22000.1", label: "10.0.22000.1" },
    RowChoice { value: "10.0.22621.0", label: "10.0.22621.0" },
    RowChoice { value: "10.0.22621.1", label: "10.0.22621.1" },
    RowChoice { value: "10.0.26100.0", label: "10.0.26100.0" },
    RowChoice { value: "10.0.26100.1", label: "10.0.26100.1" },
];

/// The kinds of processor.
const PLATFORM_TARGETS: [RowChoice; 5] = [
    RowChoice { value: "AnyCPU", label: "Any CPU" },
    RowChoice { value: "x86", label: "x86" },
    RowChoice { value: "x64", label: "x64" },
    RowChoice { value: "ARM32", label: "ARM32" },
    RowChoice { value: "ARM64", label: "ARM64" },
];

/// How the compiler treats null.
const NULLABLE_CHOICES: [RowChoice; 4] = [
    RowChoice { value: "disable", label: "Disable" },
    RowChoice { value: "enable", label: "Enable" },
    RowChoice { value: "warnings", label: "Warnings" },
    RowChoice { value: "annotations", label: "Annotations" },
];

/// Where the symbols for the debugger go.
const DEBUG_SYMBOLS: [RowChoice; 4] = [
    RowChoice { value: "none", label: "None" },
    RowChoice { value: "full", label: "A file for this operating system" },
    RowChoice { value: "portable", label: "A file for every operating system" },
    RowChoice { value: "embedded", label: "Inside the result, for every operating system" },
];

/// How strict the compiler is.
const WARNING_LEVELS: [RowChoice; 10] = [
    RowChoice { value: "0", label: "0 - No warnings" },
    RowChoice { value: "1", label: "1 - Only severe warnings" },
    RowChoice { value: "2", label: "2 - Also less severe ones" },
    RowChoice { value: "3", label: "3 - Also most others" },
    RowChoice { value: "4", label: "4 - Also those for information" },
    RowChoice { value: "5", label: "5 - Also those of C# 9" },
    RowChoice { value: "6", label: "6 - Also those of C# 10" },
    RowChoice { value: "7", label: "7 - Also those of C# 11" },
    RowChoice { value: "8", label: "8 - Also those of C# 12" },
    RowChoice { value: "9999", label: "9999 - All warnings" },
];

/// When the commands after a build run.
const POST_BUILD_TIMES: [RowChoice; 3] = [
    RowChoice { value: "Always", label: "Always" },
    RowChoice { value: "OnBuildSuccess", label: "When the build succeeds" },
    RowChoice { value: "OnOutputUpdated", label: "When the output is updated" },
];

#[cfg(test)]
#[path = "../tests/unit/property_table.rs"]
mod tests;
