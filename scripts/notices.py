#!/usr/bin/env python3
"""notices.py: prints the licences of everything built into the two programs we ship.

That is every crate they link, every package inside the board page, ONNX Runtime and the Silero
model. The texts come from the packages themselves, so run it where the build ran: after
`npm ci` in board/ and a cargo build.
"""
import json, pathlib, re, subprocess, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
TARGET = "aarch64-apple-darwin"
OURS = {"doodle-with-me", "doodle-speech"}
NAMES = re.compile(r"^(LICEN[CS]E|COPYING|NOTICE|UNLICENSE)", re.IGNORECASE)


def texts(folder):
    found = sorted(p for p in folder.iterdir() if p.is_file() and NAMES.match(p.name))
    return [p.read_text(errors="replace").strip() for p in found]


def crates():
    said = subprocess.run(
        ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", TARGET],
        cwd=ROOT, check=True, capture_output=True,
    ).stdout
    data = json.loads(said)
    packages = {p["id"]: p for p in data["packages"]}
    nodes = {n["id"]: n for n in data["resolve"]["nodes"]}
    todo = [i for i, p in packages.items() if p["name"] in OURS]
    seen = set(todo)
    while todo:
        for dep in nodes[todo.pop()]["deps"]:
            # Only what ends up in the program, not what builds or tests it.
            if any(kind["kind"] is None for kind in dep["dep_kinds"]) and dep["pkg"] not in seen:
                seen.add(dep["pkg"])
                todo.append(dep["pkg"])
    for package in sorted((packages[i] for i in seen), key=lambda p: (p["name"], p["version"])):
        if package["source"] is not None:
            yield package["name"], package["version"], package["license"], texts(pathlib.Path(package["manifest_path"]).parent)


def page():
    board = ROOT / "board"
    lock = json.loads((board / "package-lock.json").read_text())
    for path, entry in sorted(lock["packages"].items()):
        if not path.startswith("node_modules/") or entry.get("dev") or entry.get("link"):
            continue
        folder = board / path
        if not folder.is_dir():
            # An optional package for another computer.
            if entry.get("optional"):
                continue
            sys.exit(f"notices: {path} is not installed; run npm ci in board/")
        manifest = json.loads((folder / "package.json").read_text())
        yield path.rsplit("node_modules/", 1)[1], entry["version"], manifest.get("license"), texts(folder)


def main():
    print("doodle-with-me is MIT licensed. The programs also hold the work below.")
    extra = [
        ("Silero VAD (the model that hears you start talking)", "MIT", ["silero-vad.txt"]),
        ("ONNX Runtime (runs the speech models)", "MIT", ["onnxruntime.txt", "onnxruntime-third-party.txt"]),
        ("The fonts in the board page", "OFL-1.1 and MIT", ["fonts.txt"]),
    ]
    for name, licence, files in extra:
        print(f"\n{'=' * 78}\n{name}: {licence}\n")
        for file in files:
            print((ROOT / "npm/notices" / file).read_text().strip(), "\n")
    elk = ROOT / "app/vendor/elkjs"
    print(f"\n{'=' * 78}\nELK (sets out new diagrams): EPL-2.0\n")
    print((elk / "README.md").read_text().strip(), "\n")
    print((elk / "LICENSE.md").read_text().strip(), "\n")
    for name, version, licence, found in [*crates(), *page()]:
        print(f"\n{'=' * 78}\n{name} {version}: {licence or 'see below'}\n")
        print("\n\n".join(found) if found else "(The package carries no licence text of its own.)")


main()
