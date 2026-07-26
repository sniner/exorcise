//! The repair operations.
//!
//! Each operation is a self-contained rule about one class of damage. To add
//! a new one: write a module here, implement [`Operation`], and add it to
//! [`default_operations`]. Nothing else in the tool needs to change — the
//! CLI, the report and the JSON output are all driven by the [`Finding`]s an
//! operation emits.
//!
//! Order matters only in one respect: structural operations that depend on
//! the final entry set (currently [`mimetype`]) run last, so the whole list
//! is applied in the order [`default_operations`] returns.

pub mod calibre;
pub mod junk;
pub mod mimetype;

use crate::archive::{Archive, Entry};
use crate::report::{Action, Finding};

/// A single repair rule.
pub trait Operation: Send + Sync {
    /// Stable identifier, used in `--json` output and log lines.
    fn name(&self) -> &'static str;

    /// One-line description for `--list-operations`.
    fn description(&self) -> &'static str;

    /// Apply the rule, appending one [`Finding`] per change made. An
    /// operation that finds nothing to do must append nothing.
    fn apply(&self, archive: &mut Archive, findings: &mut Vec<Finding>);
}

/// Every operation, in application order.
#[must_use]
pub fn default_operations() -> Vec<Box<dyn Operation>> {
    vec![
        Box::new(calibre::CalibreLeftovers),
        Box::new(junk::OsJunk),
        // Last: it reasons about the final position of `mimetype`, so it has
        // to see the entry set the other operations left behind.
        Box::new(mimetype::MimetypeIntegrity),
    ]
}

/// How a [`DropRule`] recognises an entry.
///
/// Entry names in a ZIP are case-sensitive and EPUB content paths rely on
/// that, so path matches are exact. Junk *file names*, though, come from
/// desktop environments that are careless about case (`Thumbs.db` vs
/// `thumbs.db`), so basename matches are case-insensitive.
#[derive(Debug, Clone, Copy)]
pub enum Matcher {
    /// Exact full-path match.
    Exact(&'static str),
    /// Case-insensitive match on the last path component, at any depth.
    Basename(&'static str),
    /// Everything at or below a directory prefix.
    Prefix(&'static str),
    /// Basename starting with `marker` (case-insensitive, ignoring a leading
    /// dot) anywhere below `dir`.
    PrefixedUnder {
        dir: &'static str,
        marker: &'static str,
    },
}

impl Matcher {
    fn matches(self, entry: &Entry) -> bool {
        match self {
            Matcher::Exact(name) => entry.name == name,
            Matcher::Basename(name) => entry.basename().eq_ignore_ascii_case(name),
            Matcher::Prefix(prefix) => entry.name.starts_with(prefix),
            Matcher::PrefixedUnder { dir, marker } => {
                entry.name.starts_with(dir)
                    && entry
                        .basename()
                        .trim_start_matches('.')
                        .to_ascii_lowercase()
                        .starts_with(marker)
            }
        }
    }
}

/// One entry-removal rule: what to match, and why it goes.
#[derive(Debug, Clone, Copy)]
pub struct DropRule {
    pub matcher: Matcher,
    /// Shown to the user next to the removed entry.
    pub detail: &'static str,
}

/// Remove every entry matched by any rule, recording one finding each.
///
/// Shared by the removal-style operations so they stay declarative tables.
pub fn apply_drop_rules(
    op: &'static str,
    rules: &[DropRule],
    archive: &mut Archive,
    findings: &mut Vec<Finding>,
) {
    // Collected first so the finding can name the rule that fired; a single
    // retain pass would lose that.
    let hits: Vec<(String, &'static str)> = archive
        .entries
        .iter()
        .filter_map(|entry| {
            rules
                .iter()
                .find(|rule| rule.matcher.matches(entry))
                .map(|rule| (entry.name.clone(), rule.detail))
        })
        .collect();

    if hits.is_empty() {
        return;
    }

    let doomed: std::collections::HashSet<&str> =
        hits.iter().map(|(name, _)| name.as_str()).collect();
    archive
        .entries
        .retain(|entry| !doomed.contains(entry.name.as_str()));

    for (name, detail) in hits {
        tracing::debug!(op, entry = %name, "removing {detail}");
        findings.push(Finding::new(op, Action::Removed, name, detail));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive::Compression;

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
    fn basename_matching_ignores_case_and_depth() {
        let m = Matcher::Basename("Thumbs.db");
        assert!(m.matches(&entry("OEBPS/images/thumbs.db")));
        assert!(m.matches(&entry("Thumbs.DB")));
        assert!(!m.matches(&entry("OEBPS/thumbs.db.xhtml")));
    }

    #[test]
    fn prefixed_under_tolerates_a_leading_dot() {
        let m = Matcher::PrefixedUnder {
            dir: "META-INF/",
            marker: "calibre",
        };
        assert!(m.matches(&entry("META-INF/calibre_bookmarks.txt")));
        assert!(m.matches(&entry("META-INF/.calibre_bookmarks.txt")));
        assert!(!m.matches(&entry("META-INF/container.xml")));
        assert!(!m.matches(&entry("OEBPS/calibre_style.css")));
    }

    #[test]
    fn drop_rules_remove_and_report_once_per_entry() {
        let mut archive = Archive {
            entries: vec![
                entry("mimetype"),
                entry(".DS_Store"),
                entry("META-INF/container.xml"),
            ],
        };
        let rules = [DropRule {
            matcher: Matcher::Basename(".DS_Store"),
            detail: "macOS folder metadata",
        }];
        let mut findings = Vec::new();
        apply_drop_rules("test", &rules, &mut archive, &mut findings);

        assert_eq!(archive.entries.len(), 2);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].entry, ".DS_Store");
        assert_eq!(findings[0].action, Action::Removed);
    }
}
