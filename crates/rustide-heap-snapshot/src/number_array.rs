//! The [`NumberArray`] type.

use std::{fmt, ops::Deref, sync::Arc};

/// The values of one array of a snapshot: worked out and kept in memory, or part of something larger, such as a file that is read as if it were memory
/// (MEMPROF-120). Whoever reads them sees a slice either way. The default has none.
pub struct NumberArray<Value: 'static>(Content<Value>);

/// Where the values of a [`NumberArray`] are.
enum Content<Value: 'static> {
    /// In memory of their own.
    Owned(Vec<Value>),
    /// In what somebody else keeps.
    Shared(Arc<dyn AsRef<[Value]> + Send + Sync>),
}

impl<Value: 'static> NumberArray<Value> {
    /// Creates the array of the values that `owner` has, which has to give the same ones each time.
    pub fn shared(owner: Arc<dyn AsRef<[Value]> + Send + Sync>) -> Self {
        Self(Content::Shared(owner))
    }
}

impl<Value: 'static> Deref for NumberArray<Value> {
    type Target = [Value];

    fn deref(&self) -> &[Value] {
        match &self.0 {
            Content::Owned(values) => values,
            Content::Shared(owner) => (**owner).as_ref(),
        }
    }
}

impl<Value: 'static> AsRef<[Value]> for NumberArray<Value> {
    fn as_ref(&self) -> &[Value] {
        self
    }
}

impl<Value: 'static> From<Vec<Value>> for NumberArray<Value> {
    fn from(values: Vec<Value>) -> Self {
        Self(Content::Owned(values))
    }
}

impl<Value: 'static> Default for NumberArray<Value> {
    fn default() -> Self {
        Vec::new().into()
    }
}

impl<Value: Clone + 'static> Clone for NumberArray<Value> {
    fn clone(&self) -> Self {
        Self(match &self.0 {
            Content::Owned(values) => Content::Owned(values.clone()),
            Content::Shared(owner) => Content::Shared(Arc::clone(owner)),
        })
    }
}

impl<Value: fmt::Debug + 'static> fmt::Debug for NumberArray<Value> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_list().entries(self.iter()).finish()
    }
}

impl<Value: PartialEq + 'static, Other: AsRef<[Value]>> PartialEq<Other> for NumberArray<Value> {
    fn eq(&self, other: &Other) -> bool {
        **self == *other.as_ref()
    }
}

impl<Value: Eq + 'static> Eq for NumberArray<Value> {}

#[cfg(test)]
#[path = "../tests/unit/number_array.rs"]
mod tests;
