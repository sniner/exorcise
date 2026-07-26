//! Rendering. The business layer never prints; it produces
//! [`Report`](exorcise::Report)s, and everything user-facing happens here.

use std::io::{self, Write};

use exorcise::{Operation, Report, RunReport};

/// One line per book, plus one indented line per change.
///
/// ```text
/// book.epub: repaired (2 changes)
///   removed       META-INF/calibre_bookmarks.txt — Calibre reader state
///   recompressed  mimetype — was compressed, must be stored
/// ```
pub fn render_report(out: &mut impl Write, report: &Report, dry_run: bool) -> io::Result<()> {
    let source = report.source.display();

    if report.is_clean() {
        writeln!(out, "{source}: ok")?;
        return Ok(());
    }

    let n = report.findings.len();
    let plural = if n == 1 { "change" } else { "changes" };
    let status = if dry_run {
        "needs repair"
    } else if report.written {
        "repaired"
    } else {
        // Reachable only if a future mode reports findings without writing.
        "unchanged"
    };
    writeln!(out, "{source}: {status} ({n} {plural})")?;

    // Widest action word, so the entry names line up.
    let width = report
        .findings
        .iter()
        .map(|f| f.action.as_str().len())
        .max()
        .unwrap_or(0);
    for finding in &report.findings {
        writeln!(
            out,
            "  {:<width$}  {} — {}",
            finding.action.as_str(),
            finding.entry,
            finding.detail,
            width = width
        )?;
    }
    Ok(())
}

/// The whole run as a single JSON document.
pub fn emit_json(out: &mut impl Write, run: &RunReport) -> io::Result<()> {
    serde_json::to_writer_pretty(&mut *out, run)?;
    writeln!(out)
}

/// A JSON error document, for `--json` runs that fail before producing one.
pub fn emit_json_error(message: &str) {
    let doc = serde_json::json!({ "error": message });
    println!("{doc}");
}

/// `--list-operations`: what the tool knows how to fix, in application order.
pub fn render_operations(out: &mut impl Write, ops: &[Box<dyn Operation>]) -> io::Result<()> {
    let width = ops.iter().map(|op| op.name().len()).max().unwrap_or(0);
    for op in ops {
        writeln!(
            out,
            "{:<width$}  {}",
            op.name(),
            op.description(),
            width = width
        )?;
    }
    Ok(())
}
