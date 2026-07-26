//! Integration test against a real, published EPUB.
//!
//! The rest of the suite builds its fixtures synthetically, which keeps it
//! fast and precise but also means every book it sees was produced by this
//! crate's own writer. This test closes that gap: `examples/good/` holds a
//! book from a third-party toolchain and `examples/corrupted/` the same file
//! after Calibre's viewer got at it, so a repair can be checked against the
//! pristine original byte for byte.

use std::fs;
use std::path::{Path, PathBuf};

use exorcise::{
    Archive, Compression, MIMETYPE_CONTENT, MIMETYPE_NAME, RepairOptions, Target,
    default_operations, repair,
};

const BOOK: &str = "h-g-wells_the-first-men-in-the-moon.epub";

fn examples(kind: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("examples")
        .join(kind)
        .join(BOOK)
}

/// Copy a fixture into `dir` so a test can never write to the checked-in file.
fn scratch_copy(dir: &Path, kind: &str) -> PathBuf {
    let target = dir.join(format!("{kind}-{BOOK}"));
    fs::copy(examples(kind), &target).expect("copy fixture");
    target
}

#[test]
fn repairing_the_calibre_damaged_book_reproduces_the_pristine_download() {
    let dir = tempfile::tempdir().unwrap();
    let src = scratch_copy(dir.path(), "corrupted");
    let dst = dir.path().join("repaired.epub");

    let report = repair(
        &src,
        &Target::File(dst.clone()),
        &default_operations(),
        RepairOptions::default(),
    )
    .unwrap();

    // Exactly one thing was wrong with it, and we know which.
    assert!(report.written);
    assert_eq!(report.findings.len(), 1);
    assert_eq!(report.findings[0].op, "calibre");
    assert_eq!(report.findings[0].entry, "META-INF/calibre_bookmarks.txt");

    let pristine = Archive::read(&examples("good")).unwrap();
    let repaired = Archive::read(&dst).unwrap();

    // Entry-for-entry equality with the original download: same names in the
    // same order, same bytes, same timestamps. This is the whole promise of
    // the tool — everything that was not junk comes back untouched.
    let names: Vec<&str> = pristine.entries.iter().map(|e| e.name.as_str()).collect();
    let repaired_names: Vec<&str> = repaired.entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(repaired_names, names);

    for (before, after) in pristine.entries.iter().zip(&repaired.entries) {
        assert_eq!(after.data, before.data, "content of {}", before.name);
        assert_eq!(after.mtime, before.mtime, "timestamp of {}", before.name);
        if !before.is_dir {
            // Directory entries are the one deliberate exception: they are
            // empty, and the writer stores them rather than deflating them.
            assert_eq!(
                after.compression, before.compression,
                "compression of {}",
                before.name
            );
        }
    }
}

#[test]
fn the_repaired_book_keeps_a_conformant_ocf_signature() {
    let dir = tempfile::tempdir().unwrap();
    let src = scratch_copy(dir.path(), "corrupted");
    let dst = dir.path().join("repaired.epub");
    repair(
        &src,
        &Target::File(dst.clone()),
        &default_operations(),
        RepairOptions::default(),
    )
    .unwrap();

    let bytes = fs::read(&dst).unwrap();
    assert_eq!(&bytes[0..4], b"PK\x03\x04");
    assert_eq!(u16::from_le_bytes([bytes[8], bytes[9]]), 0, "not stored");
    assert_eq!(
        u16::from_le_bytes([bytes[28], bytes[29]]),
        0,
        "mimetype must carry no extra field"
    );
    assert_eq!(&bytes[30..38], MIMETYPE_NAME.as_bytes());
    assert_eq!(&bytes[38..38 + MIMETYPE_CONTENT.len()], MIMETYPE_CONTENT);

    let repaired = Archive::read(&dst).unwrap();
    assert_eq!(repaired.entries[0].name, MIMETYPE_NAME);
    assert_eq!(repaired.entries[0].compression, Compression::Stored);
}

#[test]
fn the_pristine_download_is_reported_clean() {
    let dir = tempfile::tempdir().unwrap();
    let path = scratch_copy(dir.path(), "good");
    let before = fs::read(&path).unwrap();

    let report = repair(
        &path,
        &Target::InPlace,
        &default_operations(),
        RepairOptions::default(),
    )
    .unwrap();

    // A book that a well-behaved toolchain produced must come out with no
    // findings at all — otherwise the operations are too eager, and this is
    // the fixture most likely to catch that.
    assert!(
        report.is_clean(),
        "unexpected findings on a pristine book: {:?}",
        report.findings
    );
    assert!(!report.written);
    assert_eq!(fs::read(&path).unwrap(), before, "file must be untouched");
}

#[test]
fn in_place_repair_of_a_real_book_matches_the_copy_mode_result() {
    let dir = tempfile::tempdir().unwrap();
    let in_place = scratch_copy(dir.path(), "corrupted");
    let src = scratch_copy(dir.path(), "corrupted");
    let dst = dir.path().join("copied.epub");
    let ops = default_operations();

    repair(&in_place, &Target::InPlace, &ops, RepairOptions::default()).unwrap();
    repair(
        &src,
        &Target::File(dst.clone()),
        &ops,
        RepairOptions::default(),
    )
    .unwrap();

    assert_eq!(
        fs::read(&in_place).unwrap(),
        fs::read(&dst).unwrap(),
        "--in-place and SRC DST must produce the same bytes"
    );
}
