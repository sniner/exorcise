//! Leftovers written by Calibre into books it merely *opened*.
//!
//! The case this targets is `META-INF/calibre_bookmarks.txt`: the viewer
//! drops the last-read position into the book itself, silently, on close.
//! The rule is a prefix match under `META-INF/` rather than an exact name so
//! sibling files from other Calibre versions are caught too — that directory
//! is reserved for OCF-defined files, so anything named `calibre*` in there
//! is by definition not part of the book.

use crate::archive::Archive;
use crate::ops::{DropRule, Matcher, Operation, apply_drop_rules};
use crate::report::Finding;

const RULES: &[DropRule] = &[DropRule {
    matcher: Matcher::PrefixedUnder {
        dir: "META-INF/",
        marker: "calibre",
    },
    detail: "Calibre reader state",
}];

pub struct CalibreLeftovers;

impl Operation for CalibreLeftovers {
    fn name(&self) -> &'static str {
        "calibre"
    }

    fn description(&self) -> &'static str {
        "Remove Calibre's reader state from META-INF/"
    }

    fn apply(&self, archive: &mut Archive, findings: &mut Vec<Finding>) {
        apply_drop_rules(self.name(), RULES, archive, findings);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive::{Compression, Entry};

    fn entry(name: &str) -> Entry {
        Entry {
            name: name.to_string(),
            data: Vec::new(),
            compression: Compression::Deflated,
            is_dir: false,
            mtime: None,
            unix_mode: None,
        }
    }

    #[test]
    fn removes_bookmarks_but_keeps_the_book() {
        let mut archive = Archive {
            entries: vec![
                entry("mimetype"),
                entry("META-INF/container.xml"),
                entry("META-INF/calibre_bookmarks.txt"),
                entry("OEBPS/content.opf"),
            ],
        };
        let mut findings = Vec::new();
        CalibreLeftovers.apply(&mut archive, &mut findings);

        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].entry, "META-INF/calibre_bookmarks.txt");
        assert_eq!(findings[0].op, "calibre");
        assert_eq!(archive.entries.len(), 3);
    }

    #[test]
    fn a_clean_book_yields_no_findings() {
        let mut archive = Archive {
            entries: vec![entry("mimetype"), entry("META-INF/container.xml")],
        };
        let mut findings = Vec::new();
        CalibreLeftovers.apply(&mut archive, &mut findings);
        assert!(findings.is_empty());
    }
}
