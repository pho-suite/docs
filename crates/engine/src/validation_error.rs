//! Neutral bounded export-structure error. Recovery and explicit Save map it separately.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ValidationError {
    Invalid(&'static str),
    Limit(&'static str),
}
