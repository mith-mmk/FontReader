//! Structured error type for `fontcore` public APIs.

use std::fmt;
use std::io::{Error as IoError, ErrorKind};

/// Structured error returned by `fontcore` public font-loading, shaping, and layout APIs.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FontError {
    /// Underlying I/O error from file or stream operations.
    Io {
        /// Standard I/O error category.
        kind: ErrorKind,
        /// Human-readable error description.
        message: String,
    },
    /// A configured [`crate::DecodeLimits`] threshold was exceeded.
    ResourceLimit {
        /// Name of the bounded resource (for example `"font input"` or `"OpenType table"`).
        resource: String,
        /// Observed size or count.
        actual: usize,
        /// Configured maximum allowed size or count.
        limit: usize,
    },
    /// Malformed, truncated, or invalid font container or OpenType table data.
    InvalidFont(String),
    /// Invalid caller-supplied argument (for example non-finite font size or invalid tag).
    InvalidInput(String),
    /// Operation or text configuration not supported by the selected face or layout mode.
    Unsupported(String),
    /// Requested face, family, or glyph resource was not found.
    NotFound(String),
    /// Input ended unexpectedly while decoding font data.
    UnexpectedEof(String),
}

impl FontError {
    /// Maps this error to the corresponding [`std::io::ErrorKind`].
    pub fn kind(&self) -> ErrorKind {
        match self {
            Self::Io { kind, .. } => *kind,
            Self::ResourceLimit { .. } | Self::InvalidFont(_) => ErrorKind::InvalidData,
            Self::InvalidInput(_) => ErrorKind::InvalidInput,
            Self::Unsupported(_) => ErrorKind::Unsupported,
            Self::NotFound(_) => ErrorKind::NotFound,
            Self::UnexpectedEof(_) => ErrorKind::UnexpectedEof,
        }
    }

    pub(crate) fn invalid_font(message: impl Into<String>) -> Self {
        Self::InvalidFont(message.into())
    }

    pub(crate) fn invalid_input(message: impl Into<String>) -> Self {
        Self::InvalidInput(message.into())
    }

    pub(crate) fn unsupported(message: impl Into<String>) -> Self {
        Self::Unsupported(message.into())
    }

    pub(crate) fn not_found(message: impl Into<String>) -> Self {
        Self::NotFound(message.into())
    }
}

impl fmt::Display for FontError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { message, .. } => f.write_str(message),
            Self::ResourceLimit {
                resource,
                actual,
                limit,
            } => write!(f, "{resource} exceeds decode limit: {actual} > {limit}"),
            Self::InvalidFont(message)
            | Self::InvalidInput(message)
            | Self::Unsupported(message)
            | Self::NotFound(message)
            | Self::UnexpectedEof(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for FontError {}

impl From<IoError> for FontError {
    fn from(err: IoError) -> Self {
        let message = err.to_string();
        match err.kind() {
            ErrorKind::InvalidData => {
                if let Some((resource, actual, limit)) = parse_resource_limit_message(&message) {
                    Self::ResourceLimit {
                        resource,
                        actual,
                        limit,
                    }
                } else {
                    Self::InvalidFont(message)
                }
            }
            ErrorKind::InvalidInput => Self::InvalidInput(message),
            ErrorKind::Unsupported => Self::Unsupported(message),
            ErrorKind::NotFound => Self::NotFound(message),
            ErrorKind::UnexpectedEof => Self::UnexpectedEof(message),
            kind => Self::Io { kind, message },
        }
    }
}

impl From<FontError> for IoError {
    fn from(err: FontError) -> Self {
        IoError::new(err.kind(), err.to_string())
    }
}

fn parse_resource_limit_message(message: &str) -> Option<(String, usize, usize)> {
    let (resource, rest) = message.split_once(" exceeds decode limit: ")?;
    let (actual_str, limit_str) = rest.split_once(" > ")?;
    let actual = actual_str.parse::<usize>().ok()?;
    let limit = limit_str.parse::<usize>().ok()?;
    Some((resource.to_string(), actual, limit))
}
