//! Remove reader-application leftovers from EPUB files and leave a valid
//! OCF container behind.
//!
//! This is deliberately not a validator — for that there is
//! [epubcheck](https://github.com/w3c/epubcheck). It knows about a small,
//! growing set of specific defects (see [`ops`]) and fixes exactly those.
//!
//! ```no_run
//! use exorcise::{RepairOptions, Target, default_operations, repair};
//! use std::path::Path;
//!
//! let ops = default_operations();
//! let report = repair(
//!     Path::new("book.epub"),
//!     &Target::InPlace,
//!     &ops,
//!     RepairOptions::default(),
//! )?;
//! println!("{} change(s)", report.findings.len());
//! # Ok::<(), exorcise::RepairError>(())
//! ```

pub mod archive;
pub mod error;
pub mod ops;
pub mod repair;
pub mod report;

pub use archive::{Archive, CONTAINER_XML, Compression, Entry, MIMETYPE_CONTENT, MIMETYPE_NAME};
pub use error::{RepairError, Result};
pub use ops::{Operation, default_operations};
pub use repair::{RepairOptions, Target, inspect, repair};
pub use report::{Action, Finding, Report, RunReport};
