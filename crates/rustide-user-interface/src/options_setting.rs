//! The [`OptionsSetting`] type.

use crate::{OptionsChoice, Setting, SettingsRegistry, options_control::OptionsControl};

/// A setting on a page of the options window: the registered setting it shows, and how (OPTIONS-070). Its stored name, its default and what it allows come from
/// the [`Setting`] itself.
///
/// There are three kinds of controls: the check box, the box for a number and the list (OPTIONS-041, OPTENV-024).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OptionsSetting {
    /// The name of the setting it shows, or `None` while there is none yet.
    setting: Option<&'static str>,
    /// The kind of control that shows it.
    control: OptionsControl,
    /// The text beside the control.
    label: &'static str,
    /// What the number counts, for a number box.
    unit: Option<&'static str>,
    /// The sentences below the label.
    description: Option<&'static str>,
    /// The name of the setting that must be on for this one to be enabled.
    depends_on: Option<&'static str>,
    /// Whether a change takes effect after a restart only.
    requires_restart: bool,
    /// What keeps agents from it.
    protection: Protection,
    /// Why there is nothing to switch yet, although the setting exists.
    unneeded_note: Option<&'static str>,
    /// Whether the user has not seen it yet.
    is_new: bool,
    /// Whether it stands further in although it depends on nothing yet (OPTENV-025).
    is_indented: bool,
}

/// What keeps AI agents from a setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Protection {
    /// Only the user may change it, like any setting that nothing else is said about.
    UserOnly,
    /// Agents may change it too.
    HarmlessForAgents,
    /// It decides what agents may do, and stands in Rustide's own section MCP, the only place for such a setting (MCPOPTIONS-051).
    McpSection,
}

impl OptionsSetting {
    /// Creates a check box labelled `label` that switches `setting`.
    pub const fn check_box(setting: &Setting<bool>, label: &'static str) -> Self {
        Self { setting: Some(setting.name), ..Self::planned(label) }
    }

    /// Creates a check box labelled `label` that switches the setting `name` of another feature, which is an on or off one. Features do not know each other, so
    /// a page with it asks first whether that setting is registered, each time, with [`crate::OptionsItem::Following`], and has [`Self::planned`] in its place
    /// while it is not.
    pub const fn check_box_named(name: &'static str, label: &'static str) -> Self {
        Self { setting: Some(name), ..Self::planned(label) }
    }

    /// Creates a check box labelled `label` for a setting that Rustide does not have yet. It is drawn in the not-implemented red and cannot be used
    /// (OPTIONS-033).
    pub const fn planned(label: &'static str) -> Self {
        Self {
            setting: None,
            control: OptionsControl::CheckBox,
            label,
            unit: None,
            description: None,
            depends_on: None,
            requires_restart: false,
            protection: Protection::UserOnly,
            unneeded_note: None,
            is_new: false,
            is_indented: false,
        }
    }

    /// Creates a box labelled `label` for the whole number of `setting`, whose type says which numbers it takes (OPTENV-024). The page is refused when the
    /// values of the setting are no whole numbers.
    pub const fn number<T>(setting: &Setting<T>, label: &'static str) -> Self {
        Self { setting: Some(setting.name), ..Self::planned_number(label) }
    }

    /// Creates a box for a number labelled `label` for a setting that Rustide does not have yet, as [`Self::planned`] does for a check box.
    pub const fn planned_number(label: &'static str) -> Self {
        Self { control: OptionsControl::Number, ..Self::planned(label) }
    }

    /// Creates a list labelled `label` that chooses one of the values of `setting`. `choices` has the name that the list shows for each value, in the order of
    /// the list (OPTENV-024). The page is refused unless these are exactly the values that the type of the setting takes.
    pub const fn choice<T>(setting: &Setting<T>, label: &'static str, choices: &'static [OptionsChoice]) -> Self {
        Self { setting: Some(setting.name), control: OptionsControl::Choice(choices), ..Self::planned(label) }
    }

    /// Creates a list labelled `label` for a setting that Rustide does not have yet, as [`Self::planned`] does for a check box.
    pub const fn planned_choice(label: &'static str) -> Self {
        Self { control: OptionsControl::Choice(&[]), ..Self::planned(label) }
    }

    /// Returns it standing as far in as a setting that depends on the one above it, for one that Rustide does not have yet and that will depend on that one
    /// (OPTENV-025).
    #[must_use]
    pub const fn indented(mut self) -> Self {
        self.is_indented = true;
        self
    }

    /// Returns the number box with `unit`, what the number counts, behind it, such as "minutes", and with two arrows at its right end that add and take away
    /// one, as Up and Down do (OPTIONS-044).
    #[must_use]
    pub const fn with_unit(mut self, unit: &'static str) -> Self {
        self.unit = Some(unit);
        self
    }

    /// Returns it with `description` below the label, one to three sentences. Without it, agents read that of the setting.
    #[must_use]
    pub const fn with_description(mut self, description: &'static str) -> Self {
        self.description = Some(description);
        self
    }

    /// Returns it indented below `setting` and disabled while that one is off. Settings in a group whose heading is a check box depend on that one without
    /// this.
    #[must_use]
    pub const fn depends_on(mut self, setting: &Setting<bool>) -> Self {
        self.depends_on = Some(setting.name);
        self
    }

    /// Returns a check box labelled `label` that switches the setting `name`, which decides what AI agents may do.
    pub(crate) const fn of_mcp_section(name: &'static str, label: &'static str) -> Self {
        Self { setting: Some(name), protection: Protection::McpSection, ..Self::planned(label) }
    }

    /// Returns it as one that can be changed only while `setting` is on, and that stands as far out as that one.
    #[must_use]
    pub(crate) const fn beside(mut self, setting: &Setting<bool>) -> Self {
        self.depends_on = Some(setting.name);
        self
    }

    /// Returns it as one that nothing needs yet: off, disabled and in the not-implemented red, with `note` at the end of its description.
    #[must_use]
    pub(crate) const fn not_needed(mut self, note: &'static str) -> Self {
        self.unneeded_note = Some(note);
        self
    }

    /// Returns it with the word New after its label when it `is_new`.
    #[must_use]
    pub(crate) const fn marked_as_new(mut self, is_new: bool) -> Self {
        self.is_new = is_new;
        self
    }

    /// Returns it saying that a change takes effect after a restart only (OPTIONS-042).
    #[must_use]
    pub const fn requires_restart(mut self) -> Self {
        self.requires_restart = true;
        self
    }

    /// Returns it as one that AI agents may change by themselves. Without this only the user may (OPTIONS-081). A setting that decides what agents may do, or
    /// that switches off a question, a limit or another protection, must not have it; for settings of the section MCP it has no effect.
    #[must_use]
    pub const fn harmless_for_agents(mut self) -> Self {
        if matches!(self.protection, Protection::UserOnly) {
            self.protection = Protection::HarmlessForAgents;
        }
        self
    }

    /// Returns it as one that only the user may change when `other`, which shows the same setting somewhere else, does not say that agents may. A setting is
    /// open to agents only when everything that shows it says so (OPTIONS-083).
    #[must_use]
    pub(crate) const fn as_protected_as(mut self, other: &Self) -> Self {
        if matches!(self.protection, Protection::HarmlessForAgents) && !other.is_harmless() {
            self.protection = Protection::UserOnly;
        }
        self
    }

    /// Returns the name of the setting it shows, if there is one yet.
    pub(crate) const fn setting(&self) -> Option<&'static str> {
        self.setting
    }

    /// Returns the kind of control that shows it.
    pub(crate) const fn control(&self) -> OptionsControl {
        self.control
    }

    /// Returns the label.
    pub(crate) const fn label(&self) -> &'static str {
        self.label
    }

    /// Returns what the number counts, for a number box with arrows.
    pub(crate) const fn unit(&self) -> Option<&'static str> {
        self.unit
    }

    /// Returns the description, if it has one.
    pub(crate) const fn description(&self) -> Option<&'static str> {
        self.description
    }

    /// Returns the name of the setting that it depends on, if it does.
    pub(crate) const fn dependency(&self) -> Option<&'static str> {
        self.depends_on
    }

    /// Returns whether a change takes effect after a restart only.
    pub(crate) const fn is_restart_required(&self) -> bool {
        self.requires_restart
    }

    /// Returns whether the feature says that agents may change the setting.
    pub(crate) const fn is_harmless(&self) -> bool {
        matches!(self.protection, Protection::HarmlessForAgents)
    }

    /// Returns whether it stands further in than the setting it depends on.
    pub(crate) const fn is_indented(&self) -> bool {
        self.is_indented || (self.depends_on.is_some() && !matches!(self.protection, Protection::McpSection))
    }

    /// Returns whether it may be on a page: a setting that decides what AI agents may do belongs to Rustide's own section only.
    pub(crate) fn is_allowed(&self) -> bool {
        self.protection == Protection::McpSection || !self.setting.is_some_and(SettingsRegistry::decides_about_agents)
    }

    /// Returns it as it may be shown: without its setting when [`Self::is_allowed`] says no, so that it is red and does nothing.
    pub(crate) fn or_planned(self) -> Self {
        if self.is_allowed() { self } else { Self { control: self.control, ..Self::planned(self.label) } }
    }

    /// Returns whether the user has not seen it yet.
    pub(crate) const fn is_new(&self) -> bool {
        self.is_new
    }

    /// Returns whether there is something to switch: the setting exists, and something follows it.
    pub(crate) const fn is_implemented(&self) -> bool {
        self.setting.is_some() && self.unneeded_note.is_none()
    }

    /// Returns why there is nothing to switch yet although the setting exists.
    pub(crate) const fn unneeded_note(&self) -> Option<&'static str> {
        self.unneeded_note
    }
}
