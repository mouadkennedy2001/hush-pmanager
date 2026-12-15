#!/usr/bin/env python3
"""Copy the transitive DLL closure of a Windows exe into a staging bin dir.

Usage:
    python scripts/bundle-dlls.py <exe> <search-dir> <dest-bin-dir>

Walks the PE import table (via pefile), following every DLL that exists in
<search-dir> (typically C:\\msys64\\ucrt64\\bin), and copies the full closure
to <dest-bin-dir>. DLLs not found in <search-dir> are assumed to be Windows
system DLLs and are only reported.

Requires: pip install pefile
"""
import pathlib
import shutil
import sys


def main() -> int:
    if len(sys.argv) != 4:
        print(__doc__)
        return 2
    exe = pathlib.Path(sys.argv[1])
    search = pathlib.Path(sys.argv[2])
    dest = pathlib.Path(sys.argv[3])
    if not exe.exists():
        print(f"missing exe: {exe}", file=sys.stderr)
        return 1
    if not search.is_dir():
        print(f"missing search dir: {search}", file=sys.stderr)
        return 1
    try:
        import pefile
    except ImportError:
        print("pefile not installed: pip install pefile", file=sys.stderr)
        return 1

    available = {p.name.lower(): p for p in search.glob("*.dll")}
    dest.mkdir(parents=True, exist_ok=True)

    queue = [exe]
    seen_files = set()
    copied = []
    missing = set()
    while queue:
        current = queue.pop()
        key = str(current).lower()
        if key in seen_files:
            continue
        seen_files.add(key)
        pe = pefile.PE(str(current), fast_load=True)
        pe.parse_data_directories(
            directories=[pefile.DIRECTORY_ENTRY["IMAGE_DIRECTORY_ENTRY_IMPORT"]]
        )
        for entry in getattr(pe, "DIRECTORY_ENTRY_IMPORT", []):
            name = entry.dll.decode("ascii", "replace")
            found = available.get(name.lower())
            if found is None:
                missing.add(name)
                continue
            target = dest / found.name
            if not target.exists():
                shutil.copy2(found, target)
                copied.append(found.name)
            queue.append(found)
        pe.close()

    print(f"copied {len(copied)} DLLs to {dest}:")
    for name in sorted(copied):
        print(f"  {name}")
    if missing:
        print("not in search dir (assumed Windows system DLLs):")
        for name in sorted(missing):
            print(f"  {name}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
