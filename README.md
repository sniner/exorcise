# exorcise

Removes the traces Calibre leaves inside your EPUB files, and puts the
container back into shape.

```sh
exorcise book.epub                 # what is wrong with this book?
exorcise dirty.epub clean.epub     # write a repaired copy
exorcise -i book.epub              # repair a book in place
exorcise -i *.epub                 # repair a whole shelf
exorcise -n -i *.epub              # just tell me which ones are dirty
```

## Why

Open a book *once* in Calibre's viewer and Calibre writes your reading position
**into the book**, as `META-INF/calibre_bookmarks.txt`. No prompt, no setting,
no way to decline. You opened a file to read it; you got back a different file.

Let that sink in. That book is somebody's copyrighted work, and the copy is
yours. A reader has exactly one job — display the document — and modifying a
copyrighted work without being asked to is not a job any reader was given.
Calibre ships with a perfectly good library database; that is where reading
positions belong. Instead it reaches into the artefact itself, because that
happened to be convenient for the application.

The damage is not theoretical either. The file's checksum changes, so backup
tools re-upload it, deduplicating archives stop recognising it, and a verified
library suddenly reports modified files with no explanation. And the bookmark
is sticky: it rides along in every copy of that book you will ever make, into
every backup, onto every device, forever.

There is no switch to turn this off. So: strip this shit back out afterwards.

The second half of the problem is that "just repack the ZIP" is not safe for
EPUBs. An EPUB is a ZIP with one extra rule (OCF §4.2): the `mimetype` entry
must be the **first** member of the archive, stored **uncompressed**, with no
extra field, containing exactly `application/epub+zip`. Most ZIP tools sort
entries alphabetically and deflate everything, which silently produces a file
that some readers no longer recognise as an EPUB at all. exorcise rebuilds
the container correctly, and fixes books that have already been wrecked this
way.

## Scope

This is **not** a validator. For that there is
[epubcheck](https://github.com/w3c/epubcheck), which is thorough and authoritative
and not what you want to run over a thousand files to strip one stray text file.

`exorcise` knows a short list of specific defects and fixes exactly those. It
never touches the content of the book — the XHTML, the OPF, the images and the
fonts come out byte-for-byte identical, with their original timestamps.

Run `exorcise --list-operations` for the current list:

| Operation  | What it does                                                          |
| ---------- | --------------------------------------------------------------------- |
| `calibre`  | Removes Calibre's reader state (`META-INF/calibre_bookmarks.txt` and any sibling `calibre*` file in that directory) |
| `os-junk`  | Removes file-manager droppings: `__MACOSX/`, `.DS_Store`, `Thumbs.db`, `desktop.ini`, `.directory`, Apple Books sidecars |
| `mimetype` | Restores the OCF signature: `mimetype` first in the archive, stored, with exactly the right content |

## Usage

```
exorcise [OPTIONS] <FILE>
exorcise [OPTIONS] <SRC> <DST>
exorcise [OPTIONS] --in-place <FILE>...
```

A single file is *inspected*: you get the same report as `--dry-run` and the
book is not touched, which makes asking "what is wrong with this one?" the
shortest command there is. Two paths write a repaired copy, leaving the source
alone. Only `--in-place` overwrites a book — because that is destructive, and
should be something you asked for.

`--json` works in all three modes, so `exorcise --json book.epub | jq …` is a
fine way to look at a book programmatically.

Options:

- `-i, --in-place` — repair the named files in place, any number of them
- `-n, --dry-run` — report what would change, write nothing
- `-f, --force` — overwrite an existing destination file
- `--json` — emit the run report as JSON on stdout
- `--list-operations` — list the repair operations and exit
- `-v, --verbose` — `-v` info, `-vv` debug, `-vvv` trace (to stderr)
- `-q, --quiet` — suppress the per-file status lines

### Exit status

| Code | Meaning                                                       |
| ---- | ------------------------------------------------------------- |
| `0`  | Success — or, when nothing was written, nothing needs repair  |
| `1`  | Nothing written: at least one book needs repair               |
| `2`  | Error (unreadable file, not an EPUB, refused to overwrite)    |

So `exorcise book.epub` and `exorcise -n -i *.epub` work as checks in a script,
while a plain `exorcise -i *.epub` exits `0` whether or not it had anything to
do.

## Safety

Losing a book to a crashed repair would be a poor trade for a deleted bookmark
file, so:

- **A clean book is never rewritten.** `--in-place` on a book with nothing to
  fix leaves the file completely alone, timestamp included.
- **Writes are atomic.** The result goes to a temporary file in the same
  directory and is `fsync`ed and renamed over the target only once it is
  complete. An interrupted run leaves the original intact.
- **File permissions are preserved.**
- **Non-EPUBs are refused.** A ZIP without `META-INF/container.xml` is not
  touched — which is what stops a mistyped `-i` from rewriting an unrelated
  archive.
- **`SRC DST` refuses to write onto its own source**, even with `--force`.
  That is what `--in-place` is for.

## Building

```sh
cargo build --release
```

Release binaries for Linux (static musl, x86-64 and aarch64) and macOS
(universal) are attached to each [release](https://github.com/sniner/exorcise/releases).

## Adding an operation

Operations live in `src/ops/`. Each one is a module implementing the
`Operation` trait: it gets the decoded archive, changes it, and appends a
`Finding` per change. Register it in `default_operations()` and it shows up in
the text output, the JSON report and `--list-operations` automatically —
nothing else needs to change.

Removal-style rules do not even need that much: they are declarative tables of
`DropRule`s (see `src/ops/junk.rs`), so a newly discovered piece of junk is a
one-line addition.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).
