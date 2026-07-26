//! What a repair did, as data.
//!
//! Operations never print. They append [`Finding`]s, and the CLI's renderer
//! turns those into text or JSON — so adding `--json` output for a new
//! operation costs nothing.

use std::path::{Path, PathBuf};

use serde::Serialize;

/// The kind of change an operation made to the container.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// An entry was dropped from the container.
    Removed,
    /// A missing required entry was created.
    Added,
    /// An entry's content was corrected in place.
    Rewritten,
    /// An entry's compression method changed.
    Recompressed,
    /// An entry moved to a different position in the container.
    Moved,
}

impl Action {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Action::Removed => "removed",
            Action::Added => "added",
            Action::Rewritten => "rewritten",
            Action::Recompressed => "recompressed",
            Action::Moved => "moved",
        }
    }
}

/// One change to one entry, attributed to the operation that made it.
#[derive(Debug, Clone, Serialize)]
pub struct Finding {
    /// Stable identifier of the operation, e.g. `calibre`.
    pub op: &'static str,
    pub action: Action,
    /// Container-relative entry name.
    pub entry: String,
    /// Short human-readable reason, e.g. "Calibre reader state".
    pub detail: String,
}

impl Finding {
    pub fn new(
        op: &'static str,
        action: Action,
        entry: impl Into<String>,
        detail: impl Into<String>,
    ) -> Self {
        Finding {
            op,
            action,
            entry: entry.into(),
            detail: detail.into(),
        }
    }
}

/// The outcome for a single input file.
#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub source: PathBuf,
    /// Where the result went. `None` when nothing was written (dry run, or
    /// an in-place run on an already-clean file).
    pub target: Option<PathBuf>,
    pub findings: Vec<Finding>,
    /// Whether a file was actually written.
    pub written: bool,
}

impl Report {
    #[must_use]
    pub fn new(source: &Path) -> Self {
        Report {
            source: source.to_path_buf(),
            target: None,
            findings: Vec::new(),
            written: false,
        }
    }

    /// True when no operation found anything to change.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.findings.is_empty()
    }
}

/// The outcome of a whole run, over one or more input files.
#[derive(Debug, Clone, Serialize)]
pub struct RunReport {
    pub dry_run: bool,
    pub reports: Vec<Report>,
}

impl RunReport {
    /// True when at least one input needed (or would need) a change.
    #[must_use]
    pub fn any_findings(&self) -> bool {
        self.reports.iter().any(|r| !r.is_clean())
    }
}
