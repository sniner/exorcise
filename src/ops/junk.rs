//! Desktop-environment droppings that end up in a book when it is packed
//! from an unzipped directory, or unpacked and repacked by a file manager.
//!
//! None of these are referenced by the OPF manifest, so removing them cannot
//! break a book — but they do make `epubcheck` complain about unmanifested
//! resources, and they leak the packer's file-system layout.

use crate::archive::Archive;
use crate::ops::{DropRule, Matcher, Operation, apply_drop_rules};
use crate::report::Finding;

const RULES: &[DropRule] = &[
    DropRule {
        matcher: Matcher::Prefix("__MACOSX/"),
        detail: "macOS resource-fork sidecar",
    },
    DropRule {
        matcher: Matcher::Basename(".DS_Store"),
        detail: "macOS folder metadata",
    },
    DropRule {
        matcher: Matcher::Basename("Thumbs.db"),
        detail: "Windows thumbnail cache",
    },
    DropRule {
        matcher: Matcher::Basename("ehthumbs.db"),
        detail: "Windows thumbnail cache",
    },
    DropRule {
        matcher: Matcher::Basename("desktop.ini"),
        detail: "Windows folder settings",
    },
    DropRule {
        matcher: Matcher::Basename(".directory"),
        detail: "KDE folder settings",
    },
    // Apple Books / iTunes sidecars. Matched at the root only: a book is
    // free to ship an asset by that name in its content directory.
    DropRule {
        matcher: Matcher::Exact("iTunesMetadata.plist"),
        detail: "Apple Books sidecar",
    },
    DropRule {
        matcher: Matcher::Exact("iTunesArtwork"),
        detail: "Apple Books sidecar",
    },
];

pub struct OsJunk;

impl Operation for OsJunk {
    fn name(&self) -> &'static str {
        "os-junk"
    }

    fn description(&self) -> &'static str {
        "Remove file-manager droppings (.DS_Store, __MACOSX/, Thumbs.db, …)"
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
            is_dir: name.ends_with('/'),
            mtime: None,
            unix_mode: None,
        }
    }

    #[test]
    fn strips_junk_at_any_depth_including_the_macosx_tree() {
        let mut archive = Archive {
            entries: vec![
                entry("mimetype"),
                entry("__MACOSX/"),
                entry("__MACOSX/OEBPS/._content.opf"),
                entry("OEBPS/images/.DS_Store"),
                entry("OEBPS/images/cover.jpg"),
                entry("iTunesMetadata.plist"),
            ],
        };
        let mut findings = Vec::new();
        OsJunk.apply(&mut archive, &mut findings);

        let kept: Vec<&str> = archive.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(kept, vec!["mimetype", "OEBPS/images/cover.jpg"]);
        assert_eq!(findings.len(), 4);
        assert!(findings.iter().all(|f| f.op == "os-junk"));
    }

    #[test]
    fn a_content_file_named_like_a_root_sidecar_survives() {
        let mut archive = Archive {
            entries: vec![entry("mimetype"), entry("OEBPS/iTunesMetadata.plist")],
        };
        let mut findings = Vec::new();
        OsJunk.apply(&mut archive, &mut findings);
        assert!(findings.is_empty());
        assert_eq!(archive.entries.len(), 2);
    }
}
