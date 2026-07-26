# Test material

```
good/h-g-wells_the-first-men-in-the-moon.epub        as downloaded
corrupted/h-g-wells_the-first-men-in-the-moon.epub   the same file after one
                                                     visit to Calibre's viewer
```

Source: [Standard Ebooks — H. G. Wells, *The First Men in the
Moon*](https://standardebooks.org/ebooks/h-g-wells/the-first-men-in-the-moon)

## Licensing

Redistributable without conditions, which is why it can live in the
repository. The source text and artwork are in the US public domain, and
Standard Ebooks dedicates its own contributions — markup, typography, cover
and metadata — to the worldwide public domain under
[CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). The dedication
is carried in the book's own `<dc:rights>`, so the file documents its status
itself.

Anything added here must be equally free. A book that merely happens to be
downloadable is not.

## Why this pair works as a fixture

- **Clean baseline.** `good/` passes epubcheck with zero errors and zero
  warnings, so anything epubcheck reports about a repaired copy is our doing.
- **Real-world structure.** 50 entries, five directory entries, a stored
  `mimetype` first, EPUB3 with cover image and endnotes — none of which the
  synthetic fixtures in `tests/common/mod.rs` exercise.
- **A single, isolated defect.** `corrupted/` differs from `good/` in exactly
  one way: Calibre appended `META-INF/calibre_bookmarks.txt`. Every other
  entry is byte-identical, so "did we change anything we shouldn't have?" is
  a direct comparison — which is what `tests/real_book.rs` does.

## Manual checks

`tests/real_book.rs` covers this automatically; these are for looking at the
output by hand.

```sh
# expect: 1 change reported, nothing written, exit status 1
cargo run -- -n -i examples/corrupted/h-g-wells_the-first-men-in-the-moon.epub

# repair into a copy, then validate the result
cargo run -- examples/corrupted/h-g-wells_the-first-men-in-the-moon.epub /tmp/fixed.epub
java -jar epubcheck.jar /tmp/fixed.epub
```

The repaired file matches `good/` entry for entry — same order, same content,
same timestamps — and epubcheck reports it valid. It is about 0.1 % larger
(447 837 vs. 447 349 bytes) because kept entries are decompressed and
re-deflated on the way through, and the deflate settings are not identical to
the ones the original packer used.
