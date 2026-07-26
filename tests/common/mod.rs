//! Fixture builder shared by the integration tests.
//!
//! Books are assembled through the library's own writer, which serialises
//! the model faithfully — so putting `mimetype` in the wrong place or
//! compressing it produces a genuinely broken container, which is exactly
//! what these tests need.

use std::fs::File;
use std::path::{Path, PathBuf};

use exorcise::{Archive, Compression, Entry, MIMETYPE_CONTENT, MIMETYPE_NAME};

#[must_use]
pub fn entry(name: &str, data: &[u8], compression: Compression) -> Entry {
    Entry {
        name: name.to_string(),
        data: data.to_vec(),
        compression,
        is_dir: name.ends_with('/'),
        mtime: None,
        unix_mode: None,
    }
}

#[must_use]
pub fn deflated(name: &str, data: &[u8]) -> Entry {
    entry(name, data, Compression::Deflated)
}

pub const CONTAINER: &[u8] = br#"<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles><rootfile full-path="OEBPS/content.opf"
    media-type="application/oebps-package+xml"/></rootfiles>
</container>"#;

/// A minimal, spec-conformant book.
#[must_use]
pub fn clean_book() -> Archive {
    Archive {
        entries: vec![
            entry(MIMETYPE_NAME, MIMETYPE_CONTENT, Compression::Stored),
            deflated("META-INF/container.xml", CONTAINER),
            deflated("OEBPS/content.opf", b"<package/>"),
        ],
    }
}

/// Write `archive` to `dir/name` and return the path.
pub fn write_book(dir: &Path, name: &str, archive: &Archive) -> PathBuf {
    let path = dir.join(name);
    let file = File::create(&path).expect("create fixture");
    archive.write_to_file(file, &path).expect("write fixture");
    path
}

/// Entry names of the book at `path`, in container order.
pub fn entry_names(path: &Path) -> Vec<String> {
    Archive::read(path)
        .expect("read book")
        .entries
        .into_iter()
        .map(|e| e.name)
        .collect()
}
