//! The [`DescribePackageResponse`] type.

use crate::{PackageDetails, PackageFailure, RequestId};

/// Ends a [`crate::DescribePackageRequest`]: nothing about it follows.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DescribePackageResponse {
    /// The request this response ends.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: DescribePackageOutcome,
}

/// How a [`crate::DescribePackageRequest`] ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum DescribePackageOutcome {
    /// The version is known.
    Described {
        /// Its details.
        details: Box<PackageDetails>,
    },
    /// The version is not there.
    NotFound,
    /// The frontend cancelled the request.
    Cancelled,
    /// The version could not be described.
    Failed {
        /// Why.
        failure: PackageFailure,
    },
}

#[cfg(test)]
#[path = "../tests/unit/describe_package_response.rs"]
mod tests;
