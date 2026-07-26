use std::path::PathBuf;

/// Errors that stop a repair before anything is written.
///
/// Everything that is merely *wrong with the book* is reported as a
/// [`Finding`](crate::report::Finding), not as an error — an error here means
/// the file could not be processed at all.
#[derive(Debug, thiserror::Error)]
pub enum RepairError {
    #[error("{path}: cannot read: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("{path}: cannot write: {source}")]
    Write {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("{path}: not a usable ZIP container: {source}")]
    Zip {
        path: PathBuf,
        #[source]
        source: zip::result::ZipError,
    },

    /// The container opens as a ZIP but has no `META-INF/container.xml`, so
    /// it is not an OCF package. Refusing here is what keeps `--in-place`
    /// from mangling an arbitrary ZIP the user pointed at by mistake.
    #[error("{path}: not an EPUB (no META-INF/container.xml)")]
    NotAnEpub { path: PathBuf },

    /// An entry uses a compression method that is not legal in an OCF
    /// container (only Stored and Deflate are), so we cannot round-trip it.
    #[error("{path}: entry '{entry}' uses unsupported compression {method}")]
    UnsupportedCompression {
        path: PathBuf,
        entry: String,
        method: String,
    },

    #[error("{path}: refusing to overwrite an existing file (use --force)")]
    TargetExists { path: PathBuf },

    /// Source and destination name the same file. `--force` deliberately
    /// does *not* unlock this: writing a book onto itself is what
    /// `--in-place` is for, and it is the mode with the safety net.
    #[error("{path}: source and destination are the same file (use --in-place)")]
    SameFile { path: PathBuf },
}

pub type Result<T> = std::result::Result<T, RepairError>;
