//! The helper's one error type: a code the server turns into `error.updates.<code>` and a plain detail written from what the helper decided, never from a
//! value it was given.

#[derive(Debug, Clone, PartialEq)]
pub struct HelperError {
    pub code: &'static str,
    pub detail: String,
    pub field: Option<String>,
}

pub type Result<T> = std::result::Result<T, HelperError>;

impl HelperError {
    pub fn new(code: &'static str, detail: impl Into<String>) -> Self {
        HelperError { code, detail: detail.into(), field: None }
    }
    pub fn invalid(field: &str, detail: impl Into<String>) -> Self {
        HelperError { code: "invalid", detail: detail.into(), field: Some(field.to_string()) }
    }
    /// A refusal the person can act on (exit 2) as opposed to a failure of the system (exit 3).
    pub fn is_refusal(&self) -> bool {
        !matches!(self.code, "io" | "command_failed" | "internal" | "apt_failed")
    }
}

impl std::fmt::Display for HelperError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.detail)
    }
}

impl From<std::io::Error> for HelperError {
    fn from(e: std::io::Error) -> Self {
        HelperError::new("io", e.to_string())
    }
}
