//! The [`UseTestCollectorsNotification`] type.

use crate::RequestId;

/// Has collectors take part in the run that a [`crate::RunTestsRequest`] with the same number asks for. It is sent right before that request; a host that was
/// asked for something else already leaves it out.
///
/// A collector is an extension of the test platform of .NET, which loads it into the processes of the run. The host adds it to the settings that it gives the
/// test platform, and changes no file of a project for it. For each test project whose tests ran, one [`crate::TestsCollectedNotification`] for each
/// collector follows, before the [`crate::RunTestsResponse`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UseTestCollectorsNotification {
    /// The request that the collectors take part in.
    pub request_id: RequestId,
    /// The collectors.
    pub collectors: Vec<TestCollector>,
}

/// A collector of the test platform, and what the host does for it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TestCollector {
    /// The name by which the test platform knows it.
    pub name: String,
    /// The type of its part inside the test program, with its namespace.
    pub in_process_type_name: String,
    /// The absolute path of its assembly, for tests of .NET. The test platform looks for the collector in the folder of that file.
    pub assembly_path: String,
    /// The same for tests of the .NET Framework, or `None` when it cannot take part in those.
    pub dotnet_framework_assembly_path: Option<String>,
    /// Its settings, in order. A name can be there more than once.
    pub settings: Vec<TestCollectorSetting>,
    /// The absolute path of a folder into which the host moves the files that it leaves. The host creates it.
    pub files_folder: String,
    /// The absolute path of a folder in which the host keeps the originals of files that the collector changes. The host creates it.
    ///
    /// Before the tests of a project run, the host copies the files there, into a folder of their own, and then writes the file `kept.json` beside them: an
    /// object whose `files` are objects with the absolute `path` of an original and the name of its `copy`. When every original is as it was after the tests,
    /// the host deletes that folder. One that is still there when the host has ended says what is to be put back.
    pub kept_folder: String,
    /// The names of the assemblies, without an extension, that the collector may change beside a test project's built file.
    pub kept_assembly_names: Vec<String>,
}

/// One setting of a [`TestCollector`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TestCollectorSetting {
    /// Its name, which the name of an XML element can be.
    pub name: String,
    /// Its value.
    pub value: String,
}

#[cfg(test)]
#[path = "../tests/unit/use_test_collectors_notification.rs"]
mod tests;
