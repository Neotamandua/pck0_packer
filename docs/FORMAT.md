# PCK0 container format

All multi-byte integers are little-endian. Parsers must read fields explicitly rather than deserializing memory-layout-dependent structs.

## Archive header

The archive header is 19 bytes. The entry table begins at offset `0x13` and
ends at `header_size`.

| Offset | Size | Type | Meaning | Confidence |
|---:|---:|---|---|---|
| `0x00` | 4 | bytes | ASCII magic `PCK0` | confirmed |
| `0x04` | 2 | `u16` | format marker; normally `15` (`0x000f`) | confirmed value, meaning unknown |
| `0x06` | 4 | `u32` | normally zero in the base format, optionally split into profile-defined index fields | dialect-specific |
| `0x0a` | 4 | `u32` | file count | confirmed |
| `0x0e` | 4 | `u32` | absolute offset immediately after the entry table | confirmed |
| `0x12` | 1 | byte | reserved; normally zero | strongly inferred reserved, semantics unknown |

## Entry record

Entry records are variable-length and stored consecutively. Let `N` be the
number of bytes in the name region, excluding the final terminator:

```text
record_size = 28 + N
```

| Relative offset | Size | Type | Meaning | Confidence |
|---:|---:|---|---|---|
| `0x00` | 2 | `u16` | complete record size, including this field and the final NUL | confirmed |
| `0x02` | 4 | `u32` | absolute payload offset from the beginning of the archive | confirmed |
| `0x06` | 4 | `u32` | reserved; normally zero | strongly inferred reserved, semantics unknown |
| `0x0a` | 4 | `u32` | uncompressed byte size | confirmed |
| `0x0e` | 4 | `u32` | complete stored zlib stream size | confirmed |
| `0x12` | 7 | bytes | compact timestamp | strongly inferred; preserve verbatim |
| `0x19` | 2 | `u16` | optional second-path offset relative to `0x1b`; zero when absent | strongly inferred |
| `0x1b` | `N` | bytes | encoded pathname bytes; may contain an internal NUL in `.patch` records | confirmed for `.package`; experimental for `.patch` |
| `0x1b + N` | 1 | byte | NUL record terminator | confirmed |

The record-size field counts encoded bytes, not characters or UTF-16 code
units. Multibyte filenames must therefore use their encoded byte length when
calculating `record_size`.

### Timestamp

The seven timestamp bytes use this compact calendar representation:

| Relative offset | Size | Type | Meaning | Confidence |
|---:|---:|---|---|---|
| `0x00` | 2 | `u16` | year | strongly inferred |
| `0x02` | 1 | byte | month (`1..12`) | strongly inferred |
| `0x03` | 1 | byte | day (`1..31`) | strongly inferred |
| `0x04` | 1 | byte | hour (`0..23`) | strongly inferred |
| `0x05` | 1 | byte | minute (`0..59`) | strongly inferred |
| `0x06` | 1 | byte | second (`0..59`) | strongly inferred |

The format omits day-of-week and milliseconds. Readers and repackers retain all
seven raw bytes even when exposing the calendar interpretation.

## Filename encoding

Pathnames are byte strings whose encoding is not declared in the archive.
Encoding can vary between archives, and ASCII-only names provide no encoding
information. The library retains the original bytes and makes decoding an
explicit caller or CLI choice.

With one pathname, `patch_target_offset` is zero and the name region contains a
single NUL-terminated string. With two pathnames, the first pathname and its NUL
are followed by the second pathname and the record's final NUL:

```text
patch_target_offset = first_path_byte_length + 1
```

The offset is relative to the beginning of the name region at `0x1b` and must be
smaller than `N`. The library exposes the strings as `source_path` and
`patch_target_path`.

## Payloads and compression

Each payload is an RFC 1950 zlib stream containing RFC 1951 DEFLATE data and an
Adler-32 trailer. `compressed_size` covers the complete zlib stream. There is no
per-entry compression-method field, and an empty file is still represented by a
zlib stream.

Payload offsets are absolute and need not follow table order. Payloads may be
adjacent or separated by unreferenced gaps and trailing bytes. No required
alignment is known. Writers may place payloads contiguously beginning at
`header_size`.

## Validation rules

A safe reader verifies:

- the 19-byte header and `PCK0` magic;
- checked arithmetic for all sizes and offsets;
- `record_size >= 28`;
- every complete record lies within `header_size`;
- the final record ends at `header_size`;
- the record terminator is zero;
- a nonzero second-path offset lies inside the name region and follows an
  embedded NUL separator;
- every payload range lies within the archive and does not enter the table;
- every zlib stream decompresses successfully; and
- decompressed bytes equal `uncompressed_size`.

Duplicate names, unsafe paths, payload overlaps, and unreferenced bytes are
verification concerns. Unreferenced gaps and trailing bytes are warnings rather
than parser failures.

## `.package` and `.patch`

| Property | `.package` | `.patch` |
|---|---|---|
| PCK0 archive and entry framing | supported | structurally modeled |
| second-path offset | zero | may point to a second pathname |
| name region | one pathname | up to two NUL-separated pathnames |
| payload compression | zlib | zlib for supported entries |
| writer support | pack or template repack | preserve existing two-path records during template repack |

`.patch` application semantics are experimental. File extensions are not format
identifiers; readers must validate the `PCK0` signature.

A runtime profile can route two-path entries under their target package or
select a codec for the table bytes between `0x13` and `header_size`. The
header and payload streams stay outside that transform. Profiled repacking
preserves the original header word and encodes the new table with the selected
codec. [Runtime profiles](profiles/README.md)
