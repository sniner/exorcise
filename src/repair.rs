//! Orchestration: read a book, run every operation over it, write the
//! result — or don't.
//!
//! Writing is always "new file, then rename": a crash or a full disk leaves
//! the original untouched rather than a truncated book. That matters most
//! for `--in-place`, which is the mode that can destroy data.

use std::fs::File;
use std::path::{Path, PathBuf};

use tempfile::NamedTempFile;

use crate::archive::Archive;
use crate::error::{RepairError, Result};
use crate::ops::Operation;
use crate::report::{Finding, Report};

/// Where the repaired book should go.
#[derive(Debug, Clone)]
pub enum Target {
    /// Replace the source file. Only writes when something actually changed.
    InPlace,
    /// Write to a separate file. Writes even for a clean source, because the
    /// user asked for that file to exist.
    File(PathBuf),
}

#[derive(Debug, Clone, Copy, Default)]
pub struct RepairOptions {
    /// Inspect and report, but write nothing.
    pub dry_run: bool,
    /// Allow an existing [`Target::File`] to be overwritten.
    pub force: bool,
}

/// Read `path` and run `operations` over it, without writing anything.
///
/// # Errors
///
/// Fails if the file cannot be read, is not a ZIP, is not an OCF package,
/// or uses a compression method outside the OCF-legal set.
pub fn inspect(path: &Path, operations: &[Box<dyn Operation>]) -> Result<(Archive, Vec<Finding>)> {
    let mut archive = Archive::read(path)?;
    if !archive.is_epub() {
        return Err(RepairError::NotAnEpub {
            path: path.to_path_buf(),
        });
    }

    let mut findings = Vec::new();
    for op in operations {
        op.apply(&mut archive, &mut findings);
    }
    Ok((archive, findings))
}

/// Repair `source` into `target`.
///
/// # Errors
///
/// In addition to the [`inspect`] failures: refuses to overwrite an existing
/// [`Target::File`] without [`RepairOptions::force`], refuses a target that
/// is the source file itself, and propagates write failures.
pub fn repair(
    source: &Path,
    target: &Target,
    operations: &[Box<dyn Operation>],
    options: RepairOptions,
) -> Result<Report> {
    let (archive, findings) = inspect(source, operations)?;

    let mut report = Report::new(source);
    report.findings = findings;

    let destination = match target {
        Target::InPlace => {
            // Rewriting a clean book would churn every timestamp and CRC in
            // it for no gain, so in-place is a no-op when there is nothing
            // to fix.
            if report.is_clean() {
                tracing::debug!(path = %source.display(), "nothing to do");
                return Ok(report);
            }
            source.to_path_buf()
        }
        Target::File(path) => {
            if path.exists() {
                if is_same_file(source, path) {
                    return Err(RepairError::SameFile { path: path.clone() });
                }
                if !options.force {
                    return Err(RepairError::TargetExists { path: path.clone() });
                }
            }
            path.clone()
        }
    };

    report.target = Some(destination.clone());

    if options.dry_run {
        return Ok(report);
    }

    write_atomically(&archive, source, &destination)?;
    report.written = true;
    Ok(report)
}

/// Write `archive` to `destination` via a temporary file in the same
/// directory, then rename it into place.
fn write_atomically(archive: &Archive, source: &Path, destination: &Path) -> Result<()> {
    let dir = destination.parent().filter(|p| !p.as_os_str().is_empty());
    let dir = dir.unwrap_or_else(|| Path::new("."));

    let temp = NamedTempFile::new_in(dir).map_err(|source| RepairError::Write {
        path: destination.to_path_buf(),
        source,
    })?;

    // A NamedTempFile is 0600; a book should keep the mode it had (or, for a
    // fresh target, the source book's). Best effort — a failure here is not
    // worth losing the repair over.
    if let Ok(metadata) = std::fs::metadata(source)
        && let Err(e) = temp.as_file().set_permissions(metadata.permissions())
    {
        tracing::warn!(path = %destination.display(), "could not carry over file permissions: {e}");
    }

    let file = temp
        .as_file()
        .try_clone()
        .map_err(|source| RepairError::Write {
            path: destination.to_path_buf(),
            source,
        })?;
    archive.write_to_file(file, destination)?;

    temp.persist(destination).map_err(|e| RepairError::Write {
        path: destination.to_path_buf(),
        source: e.error,
    })?;

    // The rename is only durable once the directory entry itself is on disk.
    if let Ok(handle) = File::open(dir)
        && let Err(e) = handle.sync_all()
    {
        tracing::debug!(dir = %dir.display(), "directory fsync failed: {e}");
    }

    Ok(())
}

/// Whether two existing paths name the same file.
///
/// Canonicalisation resolves symlinks and `..`, which is enough to catch the
/// `exorcise book.epub ./book.epub` mistake; both paths must exist, which
/// the caller has already established.
fn is_same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}
