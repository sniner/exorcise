# Changelog

Format based on [Keep a Changelog](https://keepachangelog.com).

## [0.1.1] - 2026-08-05

### Added

- **`exorcise FILE`** inspects a single book: the report you previously needed `-n -i` for is now
  what a lone filename does. Nothing is written, the exit status is still `1` when the book needs
  repair, and `--json` works as usual — so `exorcise --json book.epub | jq …` is enough to look at
  a book programmatically

### Changed

- **A single path is no longer an error.** It used to be rejected with "expected a source and a
  destination"; it now inspects that file. Two paths (`SRC DST`) and `--in-place` are unchanged,
  and overwriting a book still requires `--in-place`

## [0.1.0] - 2026-07-26

First release.

### Added

- **`exorcise SRC DST`** writes a repaired copy of a book; the source is never touched
- **`--in-place` / `-i`** repairs any number of books in place. Writes go to a temporary file
  next to the original and are renamed over it only once complete, so an interrupted run
  cannot leave a truncated book behind. File permissions are preserved, and a book that needs
  no repair is left completely alone — timestamp included
- **`--dry-run` / `-n`** reports what would change without writing anything, and exits `1` when
  at least one book needs repair — so it works as a check in a script
- **`calibre` operation** — removes `META-INF/calibre_bookmarks.txt`, the reading position
  Calibre's viewer writes into a book behind your back, along with any sibling `calibre*` file
  in that directory
- **`os-junk` operation** — removes file-manager droppings that get packed into books:
  `__MACOSX/`, `.DS_Store`, `Thumbs.db`, `ehthumbs.db`, `desktop.ini`, `.directory`, and the
  `iTunesMetadata.plist` / `iTunesArtwork` sidecars
- **`mimetype` operation** — restores the OCF container signature: the `mimetype` entry first
  in the archive, stored uncompressed, with no extra field and exactly the right content. This
  repairs books that a naive "unzip, edit, rezip" round trip has broken
- **`--json`** emits the whole run as one JSON document, with a finding per change
- **`--list-operations`** lists what the tool knows how to fix
- **`-v`/`-q`** for verbosity control

### Notes

- Book content is never modified: XHTML, OPF, images and fonts come out byte-for-byte
  identical, with their original timestamps and per-entry compression method
- A ZIP without `META-INF/container.xml` is refused rather than rewritten, so a mistyped
  `--in-place` cannot mangle an unrelated archive
- This is not a validator — use [epubcheck](https://github.com/w3c/epubcheck) for that
