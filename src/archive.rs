//! In-memory model of an EPUB's ZIP container.
//!
//! The whole archive is decoded into memory before any operation runs.
//! EPUBs are small (a few MB at most), and the alternative — streaming, or
//! copying compressed members verbatim — would rule out any operation that
//! rewrites an entry's *content* rather than just adding or dropping
//! entries. Everything the OCF spec cares about (entry order, per-entry
//! compression method) is preserved in the model, so a rewrite of an
//! already-clean book changes nothing that matters.

use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Seek, Write};
use std::path::Path;

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

use crate::error::{RepairError, Result};

/// The one entry the OCF spec pins down completely: name, content, position
/// and compression method.
pub const MIMETYPE_NAME: &str = "mimetype";
pub const MIMETYPE_CONTENT: &[u8] = b"application/epub+zip";

/// The OCF root file. Its presence is what makes a ZIP an EPUB.
pub const CONTAINER_XML: &str = "META-INF/container.xml";

/// The compression methods an OCF container may use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compression {
    Stored,
    Deflated,
}

impl Compression {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Compression::Stored => "stored",
            Compression::Deflated => "deflated",
        }
    }

    fn to_method(self) -> CompressionMethod {
        match self {
            Compression::Stored => CompressionMethod::Stored,
            Compression::Deflated => CompressionMethod::Deflated,
        }
    }
}

/// One member of the container, with the metadata worth carrying over into
/// the rewritten file.
#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    pub data: Vec<u8>,
    pub compression: Compression,
    pub is_dir: bool,
    /// Preserved so an untouched book keeps its timestamps; `None` when the
    /// source had no usable DOS timestamp.
    pub mtime: Option<DateTime>,
    pub unix_mode: Option<u32>,
}

impl Entry {
    /// A fresh, spec-conformant `mimetype` entry.
    #[must_use]
    pub fn mimetype() -> Self {
        Entry {
            name: MIMETYPE_NAME.to_string(),
            data: MIMETYPE_CONTENT.to_vec(),
            compression: Compression::Stored,
            is_dir: false,
            mtime: None,
            unix_mode: None,
        }
    }

    /// The final path component, for rules that match on the file name
    /// rather than the full path (`.DS_Store`, `Thumbs.db`, …).
    #[must_use]
    pub fn basename(&self) -> &str {
        let name = self.name.trim_end_matches('/');
        match name.rsplit_once('/') {
            Some((_, base)) => base,
            None => name,
        }
    }
}

/// An EPUB container: an ordered list of entries. Order is significant —
/// `mimetype` must come first — so operations reorder deliberately rather
/// than relying on a map.
#[derive(Debug, Clone, Default)]
pub struct Archive {
    pub entries: Vec<Entry>,
}

impl Archive {
    /// Read and fully decode the container at `path`.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be read, is not a ZIP, or contains an entry
    /// compressed with a method outside the OCF-legal set.
    pub fn read(path: &Path) -> Result<Self> {
        let file = File::open(path).map_err(|source| RepairError::Read {
            path: path.to_path_buf(),
            source,
        })?;
        let mut zip = ZipArchive::new(BufReader::new(file)).map_err(|source| RepairError::Zip {
            path: path.to_path_buf(),
            source,
        })?;

        let mut entries = Vec::with_capacity(zip.len());
        for index in 0..zip.len() {
            let mut member = zip.by_index(index).map_err(|source| RepairError::Zip {
                path: path.to_path_buf(),
                source,
            })?;
            let name = member.name().to_string();
            let compression = match member.compression() {
                CompressionMethod::Stored => Compression::Stored,
                CompressionMethod::Deflated => Compression::Deflated,
                other => {
                    return Err(RepairError::UnsupportedCompression {
                        path: path.to_path_buf(),
                        entry: name,
                        method: format!("{other:?}"),
                    });
                }
            };
            let is_dir = member.is_dir();
            let mtime = member.last_modified();
            let unix_mode = member.unix_mode();

            let mut data = Vec::with_capacity(usize::try_from(member.size()).unwrap_or(0));
            member
                .read_to_end(&mut data)
                .map_err(|source| RepairError::Read {
                    path: path.to_path_buf(),
                    source,
                })?;

            entries.push(Entry {
                name,
                data,
                compression,
                is_dir,
                mtime,
                unix_mode,
            });
        }

        Ok(Archive { entries })
    }

    /// Whether this looks like an OCF package rather than a plain ZIP.
    #[must_use]
    pub fn is_epub(&self) -> bool {
        self.position(CONTAINER_XML).is_some()
    }

    /// Index of the entry named `name`, if present.
    #[must_use]
    pub fn position(&self, name: &str) -> Option<usize> {
        self.entries.iter().position(|e| e.name == name)
    }

    /// Drop every entry for which `discard` returns true, returning the
    /// names of the entries that were dropped, in container order.
    pub fn remove_matching(&mut self, discard: impl Fn(&Entry) -> bool) -> Vec<String> {
        let mut removed = Vec::new();
        self.entries.retain(|entry| {
            if discard(entry) {
                removed.push(entry.name.clone());
                false
            } else {
                true
            }
        });
        removed
    }

    /// Serialise the container.
    ///
    /// Entries are written in model order; the caller is responsible for
    /// having put `mimetype` first (see
    /// [`ops::mimetype`](crate::ops::mimetype)). The `mimetype` entry is
    /// written with no extra field so the OCF magic sequence lands at offset
    /// 0 of the file, which is what the "is this an EPUB?" sniff of many
    /// readers looks for.
    ///
    /// # Errors
    ///
    /// Propagates any write or ZIP-encoding failure.
    pub fn write(&self, sink: impl Write + Seek, path: &Path) -> Result<()> {
        let mut zip = ZipWriter::new(sink);
        let zip_err = |source| RepairError::Zip {
            path: path.to_path_buf(),
            source,
        };

        for entry in &self.entries {
            let mut options = SimpleFileOptions::default()
                .compression_method(entry.compression.to_method())
                // Entry sizes here are book-sized; forcing ZIP64 on every
                // member would only add extra fields we do not want.
                .large_file(false);
            if let Some(mtime) = entry.mtime {
                options = options.last_modified_time(mtime);
            }
            if let Some(mode) = entry.unix_mode {
                options = options.unix_permissions(mode);
            }

            if entry.is_dir {
                zip.add_directory(entry.name.trim_end_matches('/'), options)
                    .map_err(zip_err)?;
            } else {
                zip.start_file(&entry.name, options).map_err(zip_err)?;
                zip.write_all(&entry.data)
                    .map_err(|source| RepairError::Write {
                        path: path.to_path_buf(),
                        source,
                    })?;
            }
        }

        let mut sink = zip.finish().map_err(zip_err)?;
        sink.flush().map_err(|source| RepairError::Write {
            path: path.to_path_buf(),
            source,
        })?;
        Ok(())
    }

    /// Write the container to `path`, creating it.
    ///
    /// # Errors
    ///
    /// Propagates any write or ZIP-encoding failure.
    pub fn write_to_file(&self, file: File, path: &Path) -> Result<()> {
        let mut writer = BufWriter::new(file);
        self.write(&mut writer, path)?;
        let file = writer.into_inner().map_err(|e| RepairError::Write {
            path: path.to_path_buf(),
            source: e.into_error(),
        })?;
        // Callers write to a temporary file and rename it into place, so that
        // a crash never leaves a half-written book under the original's name.
        // Without this fsync the rename could win the race against the data.
        file.sync_all().map_err(|source| RepairError::Write {
            path: path.to_path_buf(),
            source,
        })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Archive {
        Archive {
            entries: vec![
                Entry::mimetype(),
                Entry {
                    name: CONTAINER_XML.to_string(),
                    data: b"<container/>".to_vec(),
                    compression: Compression::Deflated,
                    is_dir: false,
                    mtime: None,
                    unix_mode: None,
                },
            ],
        }
    }

    #[test]
    fn basename_ignores_directories_and_trailing_slash() {
        let mut entry = Entry::mimetype();
        entry.name = "OEBPS/images/.DS_Store".to_string();
        assert_eq!(entry.basename(), ".DS_Store");
        entry.name = "__MACOSX/".to_string();
        assert_eq!(entry.basename(), "__MACOSX");
        entry.name = "mimetype".to_string();
        assert_eq!(entry.basename(), "mimetype");
    }

    #[test]
    fn mimetype_lands_at_offset_zero_without_an_extra_field() {
        let mut buf = std::io::Cursor::new(Vec::new());
        sample().write(&mut buf, Path::new("test.epub")).unwrap();
        let bytes = buf.into_inner();

        // OCF §4.2: the file must begin with the local header of an
        // uncompressed `mimetype` entry carrying no extra field, so bytes
        // 30.. spell "mimetypeapplication/epub+zip".
        assert_eq!(&bytes[0..4], b"PK\x03\x04");
        assert_eq!(u16::from_le_bytes([bytes[8], bytes[9]]), 0, "not stored");
        assert_eq!(
            u16::from_le_bytes([bytes[26], bytes[27]]),
            u16::try_from(MIMETYPE_NAME.len()).unwrap()
        );
        assert_eq!(
            u16::from_le_bytes([bytes[28], bytes[29]]),
            0,
            "mimetype must have an empty extra field"
        );
        assert_eq!(
            &bytes[30..30 + MIMETYPE_NAME.len()],
            MIMETYPE_NAME.as_bytes()
        );
        let payload = 30 + MIMETYPE_NAME.len();
        assert_eq!(
            &bytes[payload..payload + MIMETYPE_CONTENT.len()],
            MIMETYPE_CONTENT
        );
    }

    #[test]
    fn roundtrip_preserves_order_and_compression() {
        let mut buf = std::io::Cursor::new(Vec::new());
        sample().write(&mut buf, Path::new("test.epub")).unwrap();

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("book.epub");
        std::fs::write(&path, buf.into_inner()).unwrap();

        let back = Archive::read(&path).unwrap();
        assert!(back.is_epub());
        assert_eq!(back.entries[0].name, MIMETYPE_NAME);
        assert_eq!(back.entries[0].compression, Compression::Stored);
        assert_eq!(back.entries[1].compression, Compression::Deflated);
        assert_eq!(back.entries[1].data, b"<container/>");
    }

    #[test]
    fn remove_matching_reports_names_in_order() {
        let mut archive = sample();
        archive.entries.push(Entry {
            name: "META-INF/calibre_bookmarks.txt".to_string(),
            data: Vec::new(),
            compression: Compression::Deflated,
            is_dir: false,
            mtime: None,
            unix_mode: None,
        });
        let removed = archive.remove_matching(|e| e.name.contains("calibre"));
        assert_eq!(removed, vec!["META-INF/calibre_bookmarks.txt"]);
        assert_eq!(archive.entries.len(), 2);
    }
}
