//! The [`MaximumParallelProjects`] type.

use std::{
    num::{NonZeroU32, NonZeroUsize},
    sync::LazyLock,
    thread,
};

use rustide_user_interface::Setting;
use serde::{
    Deserialize, Deserializer,
    de::{Error as _, Unexpected},
};

/// How many projects are built at the same time (BUILD-016, OPTPROJ-004).
pub(crate) static MAXIMUM_PARALLEL_PROJECTS: LazyLock<Setting<MaximumParallelProjects>> = LazyLock::new(|| Setting {
    name: "build.maximum-parallel-projects",
    default: MaximumParallelProjects::for_this_computer(),
    description: "How many projects a build works on at the same time, from 1 to 32.",
});

/// A number of projects that can be built at the same time: from 1 to 32. Reading any other value fails, so that the setting's default holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub(crate) struct MaximumParallelProjects(NonZeroU32);

impl MaximumParallelProjects {
    /// The highest number.
    const LIMIT: u32 = 32;

    /// Returns the number.
    pub(crate) const fn get(self) -> NonZeroU32 {
        self.0
    }

    /// Returns the number of this computer's processors, or the highest number when there are more.
    fn for_this_computer() -> Self {
        let processor_count = thread::available_parallelism().map_or(1, NonZeroUsize::get);
        let count = u32::try_from(processor_count).unwrap_or(Self::LIMIT).min(Self::LIMIT);
        Self(NonZeroU32::new(count).unwrap_or(NonZeroU32::MIN))
    }
}

impl<'de> Deserialize<'de> for MaximumParallelProjects {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let count = u32::deserialize(deserializer)?;
        let is_possible = count <= Self::LIMIT;
        NonZeroU32::new(count)
            .filter(|_| is_possible)
            .map(Self)
            .ok_or_else(|| D::Error::invalid_value(Unexpected::Unsigned(count.into()), &"a whole number from 1 to 32"))
    }
}
