"""Writes the licences of everything that is built into the game into one file.

    python tools/licenses.py x86_64-pc-windows-gnu LICENSES.txt

Goes by what Cargo would build for that system.
"""

import json
import pathlib
import re
import subprocess
import sys

NAMES = ("license", "licence", "copying", "copyright", "notice", "unlicense")
# Those that are there for other packages, and one that doesn't have to be.
KNOWN = {"MIT", "Apache-2.0", "BSL-1.0", "MIT-0"}
RULE = "=" * 78


def built_in(system):
    """Every package that ends up in the game, by name."""
    asked = ["cargo", "metadata", "--format-version", "1", "--locked"]
    asked += ["--filter-platform", system]
    told = json.loads(subprocess.run(asked, check=True, stdout=subprocess.PIPE).stdout)
    packages = {package["id"]: package for package in told["packages"]}
    needs = {
        node["id"]: [
            dep["pkg"]
            for dep in node["deps"]
            if any(kind["kind"] is None for kind in dep["dep_kinds"])
        ]
        for node in told["resolve"]["nodes"]
    }
    left = [id for id, package in packages.items() if package["name"] == "icebreach-desktop"]
    found = set()
    while left:
        package = left.pop()
        if package not in found:
            found.add(package)
            left += needs[package]
    ours = [packages[id] for id in found if packages[id]["source"]]
    return sorted(ours, key=lambda package: (package["name"], package["version"]))


def texts(package):
    """The licences that come with a package, if any do."""
    folder = pathlib.Path(package["manifest_path"]).parent
    files = [
        file
        for file in sorted(folder.rglob("*"))
        if file.is_file()
        and file.name.lower().startswith(NAMES)
        and file.suffix.lower() in ("", ".txt", ".md", ".mit", ".apache", ".zlib")
    ]
    read = [file.read_text("utf-8", "replace").strip() for file in files]
    return [text.replace("\r\n", "\n") for text in read if len(text) > 200]


def main(system, out):
    packages = built_in(system)
    # Many share one text to the letter.
    by_text = {}
    without = ["Rust's own library, by The Rust Project Developers: MIT OR Apache-2.0"]
    for package in packages:
        name = f"{package['name']} {package['version']}"
        found = texts(package)
        for text in found:
            by_text.setdefault(text, []).append(name)
        if not found:
            if not KNOWN & set(re.split(r" OR |/", package["license"] or "")):
                sys.exit(f"{name} comes without its licence: {package['license']}")
            by = ", ".join(package["authors"]) or package["repository"] or "its authors"
            without.append(f"{name}, by {by}: {package['license']}")
    parts = [
        "Icebreach is built with the work of many others. Their licences follow, each\n"
        "after the names of what it is for."
    ]
    parts.append(
        "These say which licence they are under without including it. The same\n"
        "licences are below, for others, except MIT-0, which doesn't have to be:\n\n"
        + "\n".join(without)
    )
    for text, names in by_text.items():
        parts.append("\n".join(dict.fromkeys(names)) + "\n\n" + text)
    pathlib.Path(out).write_text(f"\n\n{RULE}\n\n".join(parts) + "\n", "utf-8")
    print(f"{len(packages)} packages, {len(by_text)} texts, {len(without)} without one")


if __name__ == "__main__":
    main(*sys.argv[1:])
