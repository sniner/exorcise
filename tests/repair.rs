//! Library-level integration tests: what a repair does to a file on disk.

mod common;

use std::fs;

use common::{CONTAINER, clean_book, deflated, entry, entry_names, write_book};
use exorcise::{
    Archive, Compression, MIMETYPE_CONTENT, MIMETYPE_NAME, RepairError, RepairOptions, Target,
    default_operations, repair,
};

/// A book carrying every defect the tool knows about at once.
fn wrecked_book() -> Archive {
    Archive {
        entries: vec![
            deflated("META-INF/container.xml", CONTAINER),
            deflated(
                "META-INF/calibre_bookmarks.txt",
                b"encoding=json+base64:\nZm9v",
            ),
            deflated("OEBPS/.DS_Store", b"\x00\x00\x00\x01Bud1"),
            deflated("__MACOSX/OEBPS/._content.opf", b"junk"),
            // Compressed, with a trailing newline, and not first.
            deflated(MIMETYPE_NAME, b"application/epub+zip\n"),
            deflated("OEBPS/content.opf", b"<package/>"),
        ],
    }
}

#[test]
fn repairs_every_known_defect_in_one_pass() {
    let dir = tempfile::tempdir().unwrap();
    let src = write_book(dir.path(), "wrecked.epub", &wrecked_book());
    let dst = dir.path().join("fixed.epub");

    let report = repair(
        &src,
        &Target::File(dst.clone()),
        &default_operations(),
        RepairOptions::default(),
    )
    .unwrap();

    assert!(report.written);
    assert_eq!(
        entry_names(&dst),
        vec![MIMETYPE_NAME, "META-INF/container.xml", "OEBPS/content.opf",]
    );

    let fixed = Archive::read(&dst).unwrap();
    assert_eq!(fixed.entries[0].compression, Compression::Stored);
    assert_eq!(fixed.entries[0].data, MIMETYPE_CONTENT);

    // Every defect reported, attributed to the operation that fixed it.
    let ops: Vec<&str> = report.findings.iter().map(|f| f.op).collect();
    assert_eq!(ops.iter().filter(|o| **o == "calibre").count(), 1);
    assert_eq!(ops.iter().filter(|o| **o == "os-junk").count(), 2);
    assert_eq!(ops.iter().filter(|o| **o == "mimetype").count(), 3);

    // And the source is untouched.
    assert_eq!(entry_names(&src).len(), 6);
}

#[test]
fn the_repaired_file_carries_the_ocf_signature_at_offset_zero() {
    let dir = tempfile::tempdir().unwrap();
    let src = write_book(dir.path(), "wrecked.epub", &wrecked_book());
    let dst = dir.path().join("fixed.epub");
    repair(
        &src,
        &Target::File(dst.clone()),
        &default_operations(),
        RepairOptions::default(),
    )
    .unwrap();

    let bytes = fs::read(&dst).unwrap();
    let head = b"PK\x03\x04";
    assert_eq!(&bytes[0..4], head);
    // Local-header extra field must be empty, so the media type sits at a
    // fixed offset — this is what a reader's EPUB sniff looks for.
    assert_eq!(u16::from_le_bytes([bytes[28], bytes[29]]), 0);
    assert_eq!(&bytes[30..38], MIMETYPE_NAME.as_bytes());
    assert_eq!(&bytes[38..38 + MIMETYPE_CONTENT.len()], MIMETYPE_CONTENT);
}

#[test]
fn in_place_leaves_a_clean_book_byte_identical() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_book(dir.path(), "clean.epub", &clean_book());
    let before = fs::read(&path).unwrap();
    let mtime_before = fs::metadata(&path).unwrap().modified().unwrap();

    let report = repair(
        &path,
        &Target::InPlace,
        &default_operations(),
        RepairOptions::default(),
    )
    .unwrap();

    assert!(report.is_clean());
    assert!(!report.written);
    assert_eq!(fs::read(&path).unwrap(), before);
    assert_eq!(
        fs::metadata(&path).unwrap().modified().unwrap(),
        mtime_before
    );
}

#[test]
fn in_place_replaces_a_dirty_book_and_keeps_its_permissions() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_book(dir.path(), "dirty.epub", &wrecked_book());

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
    }

    let report = repair(
        &path,
        &Target::InPlace,
        &default_operations(),
        RepairOptions::default(),
    )
    .unwrap();

    assert!(report.written);
    assert_eq!(entry_names(&path)[0], MIMETYPE_NAME);
    assert!(!entry_names(&path).iter().any(|n| n.contains("calibre")));

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o640, "in-place must not change the file's mode");
    }
}

#[test]
fn a_dry_run_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_book(dir.path(), "dirty.epub", &wrecked_book());
    let before = fs::read(&path).unwrap();
    let dst = dir.path().join("fixed.epub");

    let options = RepairOptions {
        dry_run: true,
        force: false,
    };
    let report = repair(
        &path,
        &Target::File(dst.clone()),
        &default_operations(),
        options,
    )
    .unwrap();

    assert!(!report.findings.is_empty());
    assert!(!report.written);
    assert!(!dst.exists());
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn a_plain_zip_is_rejected_rather_than_rewritten() {
    let dir = tempfile::tempdir().unwrap();
    let archive = Archive {
        entries: vec![entry("notes.txt", b"hello", Compression::Deflated)],
    };
    let path = write_book(dir.path(), "notes.zip", &archive);

    let err = repair(
        &path,
        &Target::InPlace,
        &default_operations(),
        RepairOptions::default(),
    )
    .unwrap_err();
    assert!(matches!(err, RepairError::NotAnEpub { .. }), "{err}");
}

#[test]
fn an_existing_target_needs_force() {
    let dir = tempfile::tempdir().unwrap();
    let src = write_book(dir.path(), "dirty.epub", &wrecked_book());
    let dst = write_book(dir.path(), "taken.epub", &clean_book());

    let ops = default_operations();
    let err = repair(
        &src,
        &Target::File(dst.clone()),
        &ops,
        RepairOptions::default(),
    )
    .unwrap_err();
    assert!(matches!(err, RepairError::TargetExists { .. }), "{err}");

    let options = RepairOptions {
        dry_run: false,
        force: true,
    };
    let report = repair(&src, &Target::File(dst.clone()), &ops, options).unwrap();
    assert!(report.written);
    assert_eq!(entry_names(&dst)[0], MIMETYPE_NAME);
}

#[test]
fn writing_a_book_onto_itself_is_refused_even_with_force() {
    let dir = tempfile::tempdir().unwrap();
    let src = write_book(dir.path(), "dirty.epub", &wrecked_book());
    let alias = dir.path().join(".").join("dirty.epub");

    let options = RepairOptions {
        dry_run: false,
        force: true,
    };
    let err = repair(&src, &Target::File(alias), &default_operations(), options).unwrap_err();
    assert!(matches!(err, RepairError::SameFile { .. }), "{err}");
}

#[test]
fn content_and_timestamps_of_untouched_entries_survive_a_repair() {
    let dir = tempfile::tempdir().unwrap();
    let mut book = wrecked_book();
    let payload = b"<package><metadata>keep me</metadata></package>";
    book.entries.push(deflated("OEBPS/chapter1.xhtml", payload));
    let src = write_book(dir.path(), "dirty.epub", &book);
    let dst = dir.path().join("fixed.epub");

    let before = Archive::read(&src).unwrap();
    repair(
        &src,
        &Target::File(dst.clone()),
        &default_operations(),
        RepairOptions::default(),
    )
    .unwrap();
    let after = Archive::read(&dst).unwrap();

    let chapter = after
        .entries
        .iter()
        .find(|e| e.name == "OEBPS/chapter1.xhtml")
        .expect("chapter survived");
    assert_eq!(chapter.data, payload);
    assert_eq!(chapter.compression, Compression::Deflated);

    let before_chapter = before
        .entries
        .iter()
        .find(|e| e.name == "OEBPS/chapter1.xhtml")
        .unwrap();
    assert_eq!(chapter.mtime, before_chapter.mtime);
}
