//! The [`ProjectMessageLimits`] type.

/// How much the messages about creating projects can hold (NEWPROJ-088 in specs/shell/new-project.md). A message past one of these limits is no message for
/// either side. Lengths are counted in characters, as [`str::chars`] does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProjectMessageLimits;

impl ProjectMessageLimits {
    /// The choices of an option, and the combinations with which an option has an effect.
    pub const CHOICE_COUNT: usize = 256;
    /// The options in a request.
    pub const CHOSEN_OPTION_COUNT: usize = 100;
    /// The length of a description of a kind, an option, a choice or a step, and of the instructions of a step.
    pub const DESCRIPTION_LENGTH: usize = 2_048;
    /// The editions of a kind.
    pub const EDITION_COUNT: usize = 32;
    /// The frameworks of an edition.
    pub const FRAMEWORK_COUNT: usize = 100;
    /// The kinds in a list.
    pub const KIND_COUNT: usize = 1_000;
    /// The labels of a kind, and its short names.
    pub const LABEL_COUNT: usize = 32;
    /// The steps that were left out.
    pub const LEFT_OUT_STEP_COUNT: usize = 100;
    /// The length of everything that names something, a path excepted.
    pub const NAME_LENGTH: usize = 256;
    /// The options of an edition.
    pub const OPTION_COUNT: usize = 100;
    /// The length of a path.
    pub const PATH_LENGTH: usize = 32_767;
    /// The files and the folders of a plan together.
    pub const PLANNED_PATH_COUNT: usize = 10_000;
    /// The project files in a response.
    pub const PROJECT_COUNT: usize = 1_000;
    /// The length of the value of an option in a request, of its default, and of the message of a failure.
    pub const TEXT_LENGTH: usize = 4_096;
}
