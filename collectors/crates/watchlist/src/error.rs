use std::fmt;
use std::path::{Path, PathBuf};

/// A data file could not be read or failed a check. Names the file and, where known, the line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadError {
    pub file: PathBuf,
    pub line: Option<usize>,
    pub message: String,
}

impl LoadError {
    pub(crate) fn new(file: &Path, line: Option<usize>, message: impl Into<String>) -> Self {
        Self {
            file: file.to_path_buf(),
            line,
            message: message.into(),
        }
    }

    pub(crate) fn from_json(file: &Path, e: &serde_json::Error) -> Self {
        let line = (e.line() > 0).then_some(e.line());
        Self::new(file, line, e.to_string())
    }
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(f, "{}:{}: {}", self.file.display(), line, self.message),
            None => write!(f, "{}: {}", self.file.display(), self.message),
        }
    }
}

impl std::error::Error for LoadError {}

/// The 1-based line of the `nth` (0-based) occurrence of `needle`, to point an error at the entry that caused it.
pub(crate) fn line_of(text: &str, needle: &str, nth: usize) -> Option<usize> {
    let (offset, _) = text.match_indices(needle).nth(nth)?;
    Some(text[..offset].bytes().filter(|b| *b == b'\n').count() + 1)
}
