"""Create new, byte-verified local archives from an explicit inventory."""
from pathlib import Path
import hashlib
import sys
import zipfile

root = Path(__file__).resolve().parents[1]
kit = "leafnote-theme-creator"
assets = ["assets/" + name for name in ("fern.png", "kitten.png", "photo.jpg", "sea.jpg")]
runtime = ["LICENSE", "轻笺主题版.exe", "外观设置.exe", "使用说明.txt", "文献阅读.leaflayout", *assets]
sources = ["LICENSE", "README.md", ".gitattributes", "docs/ai/STATE.md", "docs/ai/TODO.md",
           "Cargo.toml", "Cargo.lock", "Studio.cs", "GlobalSettings.cs", "gallery.json", "build.ps1",
           "build-creator.ps1", "使用说明.txt", "创作指南.txt", ".gitignore", "AGENTS.md",
           "HANDOFF.md", "CHANGELOG.md", "ENGINEERING.md", *assets]


def inventory():
    return (root / "tools/contents.txt").read_text(encoding="utf-8-sig").splitlines()


def pack(folder, name, base, files):
    dest = folder / name
    with zipfile.ZipFile(dest, "x", zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
        for rel in sorted(files):
            path = base / rel
            if not path.resolve().is_relative_to(base) or not path.is_file():
                raise ValueError(rel)
            archive.write(path, rel)
    with zipfile.ZipFile(dest) as archive:
        if sorted(archive.namelist()) != sorted(set(files)) or archive.testzip():
            raise ValueError(name)
        for rel in files:
            if archive.read(rel) != (base / rel).read_bytes():
                raise ValueError(rel)
    print(name, len(files), dest.stat().st_size)
    return dest


def archives():
    files = inventory()
    creator = ["LICENSE", "创作指南.txt"] + [p for p in files if p.startswith(kit + "/")]
    creator.extend(kit + "/scripts/" + p for p in ["preview.exe", *assets])
    return {
        "源码.zip": (root, sources + files),
        "便携版.zip": (root / "dist", runtime),
        "创作工具.zip": (root, creator),
    }


def main():
    out = Path(sys.argv[1]).resolve()
    builds = archives()
    if sys.argv[2:] == ["--source-only"]:
        builds = {"源码.zip": builds["源码.zip"]}
    elif sys.argv[2:]:
        raise ValueError("Unknown packaging mode")
    out.mkdir(parents=True, exist_ok=False)
    packages = [pack(out, name, *contents) for name, contents in builds.items()]
    with (out / "SHA256SUMS.txt").open("x", encoding="utf-8") as f:
        for path in packages:
            print(hashlib.sha256(path.read_bytes()).hexdigest(), path.name, sep="  ", file=f)


if __name__ == "__main__":
    main()
