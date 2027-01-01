"""Verify committed source and packaged files before staging or checking a public release."""
import argparse
from hashlib import sha256
from pathlib import Path
import re
from struct import unpack_from
import subprocess
from zipfile import ZipFile

import package


def check(ok, why):
    if not ok:
        raise ValueError(why)


def git(*args):
    return subprocess.check_output(["git", *args], cwd=package.root)


def verify_source(files):
    # The source archive follows .gitattributes, including CRLF in the CMD launcher.
    tracked = set(git("ls-tree", "-r", "--name-only", "-z", "HEAD").decode().rstrip("\0").split("\0"))
    check(not git("status", "--porcelain", "-z"), "Release from a clean commit")
    check(tracked == set(files), f"Source inventory differs from HEAD: {sorted(tracked ^ set(files))}")
    check(len(files) == len(tracked), "Duplicate source inventory entry")


def inspect(rel, raw, version):
    # Check both single-byte strings and UTF-16LE in native and managed binaries.
    flat = raw.lower().replace(b"\0", b"").replace(b"\\", b"/")
    check(not re.search(rb"[a-z]:/users/[^/]+/", flat), f"Local profile path in {rel}")
    if not rel.endswith(".exe"):
        return
    check(raw[:2] == b"MZ" and len(raw) >= 64, f"Invalid executable: {rel}")
    offset = unpack_from("<I", raw, 60)[0]
    check(raw[offset:offset+4] == b"PE\0\0", f"Missing PE header: {rel}")
    machine = unpack_from("<H", raw, offset + 4)[0]
    magic = unpack_from("<H", raw, offset + 24)[0]
    if rel == "外观设置.exe":
        check((machine, magic) == (0x14C, 0x10B) and b"BSJB" in raw, "Expected managed Studio")
    else:
        check((machine, magic) == (0x8664, 0x20B), f"Expected x64: {rel}")
        check("LeafNote.Desktop.2".encode("utf-16-le") in raw, f"Wrong window class: {rel}")
        if rel == "轻笺主题版.exe":
            check(("v" + version).encode() in raw, "Incorrect desktop version")
    check(b"leafnote.qa." not in flat and b"leaf_qa_root" not in flat, f"QA executable: {rel}")


def validate(folder, version, public):
    entries = package.archives()
    verify_source(entries["源码.zip"][1])
    result = {}
    names = {"便携版.zip": "windows-x64", "创作工具.zip": "creator", "源码.zip": "source"}
    for local, (base, files) in entries.items():
        name = f"LeafNote-{version}-{names[local]}.zip"
        path = folder / (name if public else local)
        with ZipFile(path) as archive:
            check(sorted(archive.namelist()) == sorted(set(files)), f"Unexpected contents: {path.name}")
            for rel in files:
                raw = archive.read(rel)
                check((base / rel).resolve().is_relative_to(base), f"Path outside build root: {rel}")
                check(raw == (base / rel).read_bytes(), f"Build mismatch: {rel}")
                inspect(rel, raw, version)
        digest = sha256(path.read_bytes()).hexdigest()
        print(digest, path.name, len(files), "entries")
        result[name] = path, digest
    expected = sorted(f"{digest}  {path.name}" for path, digest in result.values())
    actual = (folder / "SHA256SUMS.txt").read_text("utf-8").splitlines()
    check(sorted(actual) == expected, "Checksum mismatch")
    check({p.name for p in folder.iterdir()} == {p.name for p, _ in result.values()} | {"SHA256SUMS.txt"},
          "Unexpected file in release directory")
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("--stage", type=Path, help="write a new public folder from verify.ps1 outputs")
    args = parser.parse_args()
    cargo = (package.root / "Cargo.toml").read_text("utf-8")
    version = re.search(r'^version\s*=\s*"(\d+\.\d+\.\d+)"', cargo, re.M)[1]
    builds = validate(args.folder, version, args.stage is None)
    if args.stage:
        check(not args.stage.resolve().is_relative_to(args.folder.resolve()), "Use a separate output folder")
        args.stage.mkdir(parents=True, exist_ok=False)
        with (args.stage / "SHA256SUMS.txt").open("x", encoding="ascii", newline="\n") as manifest:
            for name, (path, digest) in sorted(builds.items()):
                with (args.stage / name).open("xb") as out:
                    out.write(path.read_bytes())
                print(digest, name, sep="  ", file=manifest)
        validate(args.stage, version, True)
    print("Verified", git("rev-parse", "HEAD").decode().strip(), "v" + version)


if __name__ == "__main__":
    main()
