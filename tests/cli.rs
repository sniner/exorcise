//! End-to-end tests of the binary: argument shapes, exit codes, output.

mod common;

use std::fs;

use assert_cmd::Command;
use common::{CONTAINER, clean_book, deflated, entry_names, write_book};
use exorcise::{Archive, MIMETYPE_NAME};
use predicates::str::contains;

fn dirty_book() -> Archive {
    Archive {
        entries: vec![
            deflated(MIMETYPE_NAME, b"application/epub+zip"),
            deflated("META-INF/container.xml", CONTAINER),
            deflated(
                "META-INF/calibre_bookmarks.txt",
                b"encoding=json+base64:\nZm9v",
            ),
            deflated("OEBPS/content.opf", b"<package/>"),
        ],
    }
}

fn cmd() -> Command {
    Command::cargo_bin("exorcise").unwrap()
}

#[test]
fn copy_mode_repairs_into_a_new_file() {
    let dir = tempfile::tempdir().unwrap();
    let src = write_book(dir.path(), "dirty.epub", &dirty_book());
    let dst = dir.path().join("clean.epub");

    cmd()
        .arg(&src)
        .arg(&dst)
        .assert()
        .success()
        .stdout(contains("repaired"))
        .stdout(contains("META-INF/calibre_bookmarks.txt"));

    assert!(!entry_names(&dst).iter().any(|n| n.contains("calibre")));
    // The source book is left exactly as it was.
    assert!(entry_names(&src).iter().any(|n| n.contains("calibre")));
}

#[test]
fn a_clean_book_reports_ok_and_succeeds() {
    let dir = tempfile::tempdir().unwrap();
    let src = write_book(dir.path(), "clean.epub", &clean_book());

    cmd()
        .arg("-i")
        .arg(&src)
        .assert()
        .success()
        .stdout(contains("ok"));
}

#[test]
fn dry_run_exits_one_when_a_book_needs_repair() {
    let dir = tempfile::tempdir().unwrap();
    let dirty = write_book(dir.path(), "dirty.epub", &dirty_book());
    let clean = write_book(dir.path(), "clean.epub", &clean_book());
    let before = fs::read(&dirty).unwrap();

    cmd()
        .args(["-n", "-i"])
        .arg(&dirty)
        .assert()
        .code(1)
        .stdout(contains("needs repair"));
    assert_eq!(fs::read(&dirty).unwrap(), before, "dry run must not write");

    cmd().args(["-n", "-i"]).arg(&clean).assert().success();
}

#[test]
fn in_place_handles_several_books_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let a = write_book(dir.path(), "a.epub", &dirty_book());
    let b = write_book(dir.path(), "b.epub", &dirty_book());

    cmd().arg("-i").arg(&a).arg(&b).assert().success();

    for path in [&a, &b] {
        assert!(!entry_names(path).iter().any(|n| n.contains("calibre")));
    }
}

#[test]
fn one_bad_book_does_not_stop_the_shelf() {
    let dir = tempfile::tempdir().unwrap();
    let good = write_book(dir.path(), "good.epub", &dirty_book());
    let bad = dir.path().join("missing.epub");

    cmd()
        .arg("-i")
        .arg(&bad)
        .arg(&good)
        .assert()
        .code(2)
        .stderr(contains("error:"));

    // The readable book was still repaired.
    assert!(!entry_names(&good).iter().any(|n| n.contains("calibre")));
}

#[test]
fn copy_mode_rejects_a_wrong_number_of_paths() {
    let dir = tempfile::tempdir().unwrap();
    let src = write_book(dir.path(), "dirty.epub", &dirty_book());

    cmd()
        .arg(&src)
        .arg(dir.path().join("b.epub"))
        .arg(dir.path().join("c.epub"))
        .assert()
        .code(2)
        .stderr(contains("exactly 2 paths"));
}

#[test]
fn a_single_book_is_inspected_and_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let dirty = write_book(dir.path(), "dirty.epub", &dirty_book());
    let clean = write_book(dir.path(), "clean.epub", &clean_book());
    let before = fs::read(&dirty).unwrap();

    // Same run as `-n -i`: report, exit 1, write nothing.
    cmd()
        .arg(&dirty)
        .assert()
        .code(1)
        .stdout(contains("needs repair"))
        .stdout(contains("META-INF/calibre_bookmarks.txt"));
    assert_eq!(
        fs::read(&dirty).unwrap(),
        before,
        "inspecting must not write"
    );

    cmd().arg(&clean).assert().success().stdout(contains("ok"));
}

#[test]
fn inspecting_a_single_book_can_report_as_json() {
    let dir = tempfile::tempdir().unwrap();
    let src = write_book(dir.path(), "dirty.epub", &dirty_book());

    let output = cmd()
        .arg("--json")
        .arg(&src)
        .assert()
        .code(1)
        .get_output()
        .stdout
        .clone();

    let doc: serde_json::Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(doc["dry_run"], true);
    assert_eq!(doc["reports"][0]["written"], false);
    assert_eq!(
        doc["reports"][0]["findings"][0]["entry"],
        "META-INF/calibre_bookmarks.txt"
    );
}

#[test]
fn json_output_carries_the_findings() {
    let dir = tempfile::tempdir().unwrap();
    let src = write_book(dir.path(), "dirty.epub", &dirty_book());
    let dst = dir.path().join("clean.epub");

    let output = cmd()
        .arg("--json")
        .arg(&src)
        .arg(&dst)
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();

    let doc: serde_json::Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(doc["dry_run"], false);
    let findings = doc["reports"][0]["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 2);
    assert_eq!(findings[0]["op"], "calibre");
    assert_eq!(findings[0]["action"], "removed");
    assert_eq!(findings[0]["entry"], "META-INF/calibre_bookmarks.txt");
    assert_eq!(findings[1]["op"], "mimetype");
    assert_eq!(findings[1]["action"], "recompressed");
    assert_eq!(doc["reports"][0]["written"], true);
}

#[test]
fn list_operations_needs_no_book() {
    cmd()
        .arg("--list-operations")
        .assert()
        .success()
        .stdout(contains("calibre"))
        .stdout(contains("os-junk"))
        .stdout(contains("mimetype"));
}

#[test]
fn quiet_suppresses_the_status_lines() {
    let dir = tempfile::tempdir().unwrap();
    let src = write_book(dir.path(), "dirty.epub", &dirty_book());

    cmd()
        .args(["-q", "-i"])
        .arg(&src)
        .assert()
        .success()
        .stdout(predicates::str::is_empty());
}
