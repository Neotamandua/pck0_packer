"""Verify an installed CLI on a plaintext-index PCK0 package containing Lua and one text file.

Run from any directory. The supplied archive and game installation are opened read-only.
The comparator independently reads the archive table and decompresses each member with zlib.
"""

import argparse
import hashlib
import json
from pathlib import Path, PurePosixPath
import os
import struct
import subprocess
import tempfile
import zlib


def member_index(stream):
    header = stream.read(19)
    if header[:4] != b"PCK0":
        raise ValueError("the fixture must be a PCK0 archive")
    count, end = struct.unpack_from("<II", header, 10)
    index = stream.read(end - 19)
    cursor = 0
    result = {}
    for _ in range(count):
        size, offset, raw_size, packed_size = struct.unpack_from("<HI4xII", index, cursor)
        if size < 28 or cursor + size > len(index):
            raise ValueError("invalid index in acceptance fixture")
        name = index[cursor + 27 : cursor + size].rstrip(b"\0")
        if not name or b"\0" in name or name in result:
            raise ValueError("expected unique single-path package members")
        result[name] = (offset, raw_size, packed_size)
        cursor += size
    if cursor != len(index):
        raise ValueError("unexpected index length")
    return result


def payload(stream, entry):
    offset, raw_size, packed_size = entry
    stream.seek(offset)
    data = zlib.decompress(stream.read(packed_size))
    if len(data) != raw_size:
        raise ValueError("wrong decompressed size")
    return data


def archive_hash(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def run():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", type=Path, required=True)
    parser.add_argument("--archive", type=Path, required=True)
    parser.add_argument("--assets-root", type=Path, required=True)
    parser.add_argument("--profile", required=True, help="installed profile ID or absolute JSON path")
    parser.add_argument("--edit", required=True, help="relative path of an unrelated text member")
    parser.add_argument("--encoding", default="gbk", help="encoding of the archive member names")
    args = parser.parse_args()
    archive = args.archive.resolve(strict=True)
    cli = args.cli.resolve(strict=True)
    assets = args.assets_root.resolve(strict=True)
    original_hash = archive_hash(archive)
    member = PurePosixPath(args.edit.replace("\\", "/"))
    if member.is_absolute() or ".." in member.parts or member.suffix.lower() != ".txt":
        parser.error("--edit must be a relative text member, e.g. scripts/readme.txt")

    with tempfile.TemporaryDirectory(prefix="pcktool-roundtrip-") as work:
        root = Path(work)
        raw, analysis, rebuilt = root / "raw", root / "analysis", root / "rebuilt.package"

        def cli_run(*arguments):
            with tempfile.TemporaryFile() as output:
                cmd = [cli, "--profile", args.profile, "--encoding", args.encoding, *arguments]
                code = subprocess.run(cmd, cwd=root, stdout=output, stderr=subprocess.STDOUT).returncode
                if code:
                    output.seek(0, os.SEEK_END)
                    output.seek(max(0, output.tell() - 1500))
                    raise RuntimeError(output.read().decode("utf-8", errors="replace"))

        cli_run("extract", archive, raw, "--analysis-dir", analysis, "--assets-root", assets)
        target = raw.joinpath(*member.parts).resolve(strict=True)
        if not target.is_relative_to(raw):
            raise ValueError("the chosen member is outside the disposable extraction")
        change = b"\nPCK0 round-trip acceptance check\n"
        with target.open("ab") as out:
            out.write(change)
        cli_run("repack", archive, raw, rebuilt)
        cli_run("verify", rebuilt)

        edited = False
        decoded = 0
        changed_lua = 0
        with archive.open("rb") as before, rebuilt.open("rb") as after:
            source, rebuilt_index = member_index(before), member_index(after)
            if source.keys() != rebuilt_index.keys():
                raise ValueError("repack added, removed or renamed a member")
            for name, entry in source.items():
                rel = PurePosixPath(name.decode(args.encoding).replace("\\", "/"))
                if rel.is_absolute() or ".." in rel.parts:
                    raise ValueError("invalid fixture path")
                original = payload(before, entry)
                expected = original
                if rel == member:
                    edited = True
                    expected += change
                if payload(after, rebuilt_index[name]) != expected:
                    raise ValueError(f"rebuilt payload mismatch for {rel}")
                if original.startswith(b"\x1bLua\x51") and rel.suffix.lower() == ".lua":
                    side = analysis.joinpath(*rel.parts).read_bytes()
                    if len(side) != len(original) or side[:12] != original[:12]:
                        raise ValueError(f"invalid analysis output for {rel}")
                    decoded += 1
                    changed_lua += int(side != original)
        if not edited or changed_lua == 0 or original_hash != archive_hash(archive):
            raise ValueError("expected one edit, at least one decoded Lua chunk, and an untouched input archive")
        print(json.dumps({"members": len(source), "modified": str(member), "unchanged_payloads": len(source)-1,
                          "lua_sidecars": decoded, "lua_transformed": changed_lua, "input_sha256": original_hash}))


if __name__ == "__main__":
    run()
