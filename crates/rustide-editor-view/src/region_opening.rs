//! The `#region` blocks of a document that is opened: they start collapsed, except those that the user has expanded in the file before (EDITOR-150,
//! EDITOR-151).

use std::collections::HashSet;

use gpui::App;
use rustide_commands::{CommandArguments, CommandError, CommandId};
use rustide_editor::{EditorModel, NamedRegion, RegionIndex, StructureKind, StructureProvider, may_have_named_regions};
use rustide_text::{ByteOffset, TextSnapshot};
use rustide_user_interface::{Setting, SettingsRegistry};
use rustide_workspace::RegionChoice;

use crate::{
    EditorView, editor_commands::OutliningAction, editor_navigation::expand_collapsed_regions, editor_view::apply_outlining, region_memory::RegionMemory,
};

/// Whether `#region` blocks start collapsed (EDITOR-150).
pub(crate) const COLLAPSE_REGIONS_ON_FILE_OPEN: Setting<bool> = Setting {
    name: "editor.collapse-regions-on-file-open",
    default: true,
    description: "Whether the #region blocks of a file are collapsed when it is opened, except those that were expanded by hand before.",
};

/// The regions of a text that was just read, found together with it, so that its first drawing has its blocks collapsed already.
#[derive(Debug)]
pub(crate) struct OpeningRegions {
    /// All regions of the text.
    regions: RegionIndex,
    /// The `#region` blocks among them.
    named: Vec<NamedRegion>,
}

impl OpeningRegions {
    /// Finds the regions of `snapshot` with `provider`, or returns `None` when no block is among them that could start collapsed. This goes through the whole
    /// text, so it runs on a background thread; a text without the word costs a search for it.
    pub(crate) fn find(provider: &dyn StructureProvider, snapshot: &TextSnapshot) -> Option<Self> {
        if !may_have_named_regions(snapshot) {
            return None;
        }
        let regions = RegionIndex::new(provider.regions(snapshot), snapshot);
        let named = NamedRegion::all_in(&regions, snapshot);
        (!named.is_empty()).then_some(Self { regions, named })
    }

    /// Gives `model`, which holds the text, its regions, with the blocks collapsed that start collapsed in the file of `view`.
    pub(crate) fn put_into(self, model: &mut EditorModel, view: &EditorView, app: &App) {
        let remembered = remembered_choice(app);
        let of_file = RegionMemory::of_file(app, view.file_path());
        let headers: HashSet<ByteOffset> = self
            .named
            .iter()
            .filter(|region| {
                let is_remembered = of_file.as_ref().is_some_and(|regions| regions.has(&region.place, remembered));
                is_remembered == (remembered == RegionChoice::Collapsed)
            })
            .map(|region| region.header)
            .collect();
        let regions = self.regions.at_version(model.version()).with_collapsed(&headers);
        model.set_region_index(regions.clone());
        model.collapse_as_in(&regions);
    }
}

/// Registers the setting, and begins to remember what the user expands.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when this was called before.
pub(crate) fn register_region_opening(app: &mut App) -> Result<(), CommandError> {
    SettingsRegistry::register(app, &COLLAPSE_REGIONS_ON_FILE_OPEN).map_err(|name| CommandError::DuplicateId { id: CommandId::new(name) })?;
    RegionMemory::register(app).map_err(|error| {
        tracing::error!(%error, "it cannot be remembered which regions are expanded");
        CommandError::DuplicateId { id: CommandId::new(COLLAPSE_REGIONS_ON_FILE_OPEN.name) }
    })
}

/// Returns which choice of the user differs from how blocks start by the setting, and is remembered for that.
fn remembered_choice(app: &App) -> RegionChoice {
    if SettingsRegistry::get(app, &COLLAPSE_REGIONS_ON_FILE_OPEN) { RegionChoice::Expanded } else { RegionChoice::Collapsed }
}

impl EditorView {
    /// Returns whether the `#region` blocks start as the setting and the user have it: those of a document. A peek view, a preview, a comparison and the text
    /// in the tab of a feature show everything (EDITOR-154), and a new document has no file to remember them for.
    pub(crate) fn remembers_regions(&self) -> bool {
        !self.embedding.is_inside() && self.look_in_tab.is_none() && self.new_name.is_none()
    }

    /// Expands the collapsed regions that hide an end of the selection that `arguments` give, because a command puts the caret there (EDITOR-153). What is no
    /// place in the text is left to the command to refuse. The mouse does not come here: a press beside a collapsed region leaves it as it is.
    /// The row of the folded lines of a comparison can have the caret, so it stays (COMPARE-055).
    pub(crate) fn open_regions_around(&mut self, arguments: &CommandArguments) {
        let Ok(model) = self.model_mut() else { return };
        let ends = ["anchor", "head"].map(|name| arguments.get(name).map(str::parse::<usize>));
        if ends.iter().flatten().any(Result::is_err) {
            return;
        }
        let snapshot = model.snapshot();
        for end in ends.into_iter().flatten().flatten() {
            expand_collapsed_regions(model, snapshot.floor_to_character(ByteOffset::new(end)));
        }
    }

    /// Collapses or expands regions as `action` says, and remembers what the user has made of `#region` blocks that way (EDITOR-151).
    ///
    /// # Errors
    ///
    /// Returns why nothing can be collapsed or expanded.
    pub(crate) fn run_outlining(&mut self, action: OutliningAction, arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
        let model = self.model_mut()?;
        let before = model.outlining().regions().clone();
        apply_outlining(model, action, arguments)?;
        let is_about_all = match action {
            OutliningAction::ToggleExpansion | OutliningAction::ToggleAtLine => false,
            OutliningAction::ToggleAll => true,
            // Outlining is only off for the moment.
            OutliningAction::Stop | OutliningAction::Start => return Ok(()),
        };
        if !self.remembers_regions() {
            return Ok(());
        }
        let changed_model = self.model_mut()?;
        let (regions, snapshot) = (changed_model.outlining().regions(), changed_model.snapshot());
        let named = if is_about_all {
            NamedRegion::all_in(regions, &snapshot)
        } else {
            // Naming all blocks of a large file for one of them would hold up the user.
            let has_changed = |header: &ByteOffset| regions.is_collapsed(*header) != before.is_collapsed(*header);
            let changed = regions.iter().filter(|region| region.kind == StructureKind::Directive).map(|region| region.header).filter(has_changed);
            changed.filter_map(|header| NamedRegion::at(header, regions, &snapshot)).collect()
        };
        let choice = |region: NamedRegion| {
            let is_collapsed = regions.is_collapsed(region.header);
            (region.place, if is_collapsed { RegionChoice::Collapsed } else { RegionChoice::Expanded })
        };
        let chosen: Vec<_> = named.into_iter().map(choice).collect();
        if !chosen.is_empty() {
            RegionMemory::choose(app, self.file_path(), chosen, remembered_choice(app));
        }
        Ok(())
    }
}
