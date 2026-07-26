//! The OCF container signature.
//!
//! OCF 3 §4.2 pins `mimetype` down completely: it must be the *first* entry
//! in the ZIP, stored uncompressed, with no extra field, and its content
//! must be exactly `application/epub+zip` with no trailing newline. Together
//! that puts the byte sequence `mimetype` + the media type at a fixed offset
//! at the head of the file, which is how readers sniff an EPUB before
//! parsing the central directory.
//!
//! Anything that rewrites a book with a naive ZIP library breaks this — the
//! entry ends up deflated, or sorted alphabetically into the middle of the
//! archive. This operation restores all four properties. The "no extra
//! field" part is the writer's job (see [`Archive::write`](crate::archive::Archive::write)).

use crate::archive::{Archive, Compression, Entry, MIMETYPE_CONTENT, MIMETYPE_NAME};
use crate::ops::Operation;
use crate::report::{Action, Finding};

pub struct MimetypeIntegrity;

impl Operation for MimetypeIntegrity {
    fn name(&self) -> &'static str {
        "mimetype"
    }

    fn description(&self) -> &'static str {
        "Restore the mimetype entry: first in the archive, stored, exact content"
    }

    fn apply(&self, archive: &mut Archive, findings: &mut Vec<Finding>) {
        let op = self.name();

        let Some(index) = archive.position(MIMETYPE_NAME) else {
            tracing::debug!(op, "no mimetype entry, creating one");
            archive.entries.insert(0, Entry::mimetype());
            findings.push(Finding::new(
                op,
                Action::Added,
                MIMETYPE_NAME,
                "missing OCF container signature",
            ));
            return;
        };

        // Move first, then fix in place: after this the entry is at 0 and the
        // remaining checks need no index juggling.
        if index != 0 {
            let entry = archive.entries.remove(index);
            archive.entries.insert(0, entry);
            findings.push(Finding::new(
                op,
                Action::Moved,
                MIMETYPE_NAME,
                format!("was entry #{} of the archive, must be first", index + 1),
            ));
        }

        let entry = &mut archive.entries[0];

        if entry.compression != Compression::Stored {
            entry.compression = Compression::Stored;
            findings.push(Finding::new(
                op,
                Action::Recompressed,
                MIMETYPE_NAME,
                "was compressed, must be stored",
            ));
        }

        if entry.data != MIMETYPE_CONTENT {
            // Trailing whitespace is the usual cause (a text editor, or a
            // packer that "helpfully" terminates the line); say so, because
            // it looks like a no-op change in a diff otherwise.
            let detail = if entry.data.trim_ascii() == MIMETYPE_CONTENT {
                "had stray whitespace around the media type"
            } else {
                "did not contain the EPUB media type"
            };
            entry.data = MIMETYPE_CONTENT.to_vec();
            findings.push(Finding::new(op, Action::Rewritten, MIMETYPE_NAME, detail));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, compression: Compression, data: &[u8]) -> Entry {
        Entry {
            name: name.to_string(),
            data: data.to_vec(),
            compression,
            is_dir: false,
            mtime: None,
            unix_mode: None,
        }
    }

    fn run(archive: &mut Archive) -> Vec<Finding> {
        let mut findings = Vec::new();
        MimetypeIntegrity.apply(archive, &mut findings);
        findings
    }

    #[test]
    fn a_conformant_container_is_left_alone() {
        let mut archive = Archive {
            entries: vec![
                entry(MIMETYPE_NAME, Compression::Stored, MIMETYPE_CONTENT),
                entry("META-INF/container.xml", Compression::Deflated, b"<c/>"),
            ],
        };
        assert!(run(&mut archive).is_empty());
    }

    #[test]
    fn a_missing_entry_is_created_at_the_front() {
        let mut archive = Archive {
            entries: vec![entry(
                "META-INF/container.xml",
                Compression::Deflated,
                b"<c/>",
            )],
        };
        let findings = run(&mut archive);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].action, Action::Added);
        assert_eq!(archive.entries[0].name, MIMETYPE_NAME);
        assert_eq!(archive.entries[0].compression, Compression::Stored);
        assert_eq!(archive.entries[0].data, MIMETYPE_CONTENT);
    }

    #[test]
    fn a_misplaced_compressed_entry_is_moved_and_stored() {
        let mut archive = Archive {
            entries: vec![
                entry("META-INF/container.xml", Compression::Deflated, b"<c/>"),
                entry(MIMETYPE_NAME, Compression::Deflated, MIMETYPE_CONTENT),
            ],
        };
        let findings = run(&mut archive);
        let actions: Vec<Action> = findings.iter().map(|f| f.action).collect();
        assert_eq!(actions, vec![Action::Moved, Action::Recompressed]);
        assert_eq!(archive.entries[0].name, MIMETYPE_NAME);
        assert_eq!(archive.entries.len(), 2);
    }

    #[test]
    fn trailing_whitespace_is_reported_as_such() {
        let mut archive = Archive {
            entries: vec![entry(
                MIMETYPE_NAME,
                Compression::Stored,
                b"application/epub+zip\n",
            )],
        };
        let findings = run(&mut archive);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].action, Action::Rewritten);
        assert!(findings[0].detail.contains("whitespace"));
        assert_eq!(archive.entries[0].data, MIMETYPE_CONTENT);
    }

    #[test]
    fn wrong_content_is_replaced() {
        let mut archive = Archive {
            entries: vec![entry(MIMETYPE_NAME, Compression::Stored, b"text/plain")],
        };
        let findings = run(&mut archive);
        assert_eq!(findings[0].action, Action::Rewritten);
        assert_eq!(archive.entries[0].data, MIMETYPE_CONTENT);
    }
}
