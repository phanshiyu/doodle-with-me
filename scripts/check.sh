#!/bin/sh
# The gate for the Rust side: the app and the speech process. With DOODLE_MODELS set to a models
# folder it also runs the tests that need the model files. Run it as `heavy scripts/check.sh` on a
# small computer.
set -eu
cd "$(dirname "$0")/.."

# The app puts the built board page into the program, and its tests load it.
if [ ! -f board/dist/index.html ]; then
  echo "build the board first: cd board && npm ci && npm run build" >&2
  exit 1
fi

cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
# Building has no limit; a test run that hangs is killed and names the test.
cargo test --locked --workspace --no-run
# The tests inside the programs, the calls played against the built app, and the examples in the
# docs each have their own limit: together they take about 300 s on GitHub's Macs.
python3 -I scripts/limit 300 cargo test --locked --workspace --lib --bins
python3 -I scripts/limit 300 cargo test --locked --workspace --test '*'
python3 -I scripts/limit 300 cargo test --locked --workspace --doc
if [ -n "${DOODLE_MODELS:-}" ]; then
  cargo test --locked --workspace --release --no-run
  python3 -I scripts/limit 300 cargo test --locked --workspace --release -- --ignored
fi
cargo deny --locked check
# An eval whose tests fail has to fail: a stand-in for cargo that fails, and one eval run with it.
fake=$(mktemp -d)
printf '#!/bin/sh\nexit 1\n' > "$fake/cargo"
chmod +x "$fake/cargo"
if PATH="$fake:$PATH" scripts/eval drawing > /dev/null 2>&1; then
  rm -rf "$fake"
  echo "scripts/eval passes when its tests fail" >&2
  exit 1
fi
rm -rf "$fake"
# What keeps a worse voice or worse hearing out of a release has to notice one.
python3 -I - <<'PY'
import importlib.machinery, importlib.util
loader = importlib.machinery.SourceFileLoader("hearing", "scripts/evals/hearing")
hearing = importlib.util.module_from_spec(importlib.util.spec_from_loader("hearing", loader))
loader.exec_module(hearing)
key = ("judge", "speech", "lost")
clips = {("judge", "speech", "clips"): (42, 42, 42)}
for before, after, bad in [
    ({key: (3, 3, 4)}, {key: (6, 5, 6)}, True),
    ({key: (3, 3, 4)}, {key: (4, 4, 5)}, False),
    ({key: (3, 3, 4)}, {}, False),
    ({}, {key: (2, 2, 2)}, True),
    ({("judge", "speech", "stop_ms"): (400, 400, 410)}, {}, True),
]:
    assert bool(hearing.worse({**clips, **before}, {**clips, **after})) == bad, (before, after)
assert hearing.worse(clips, {("judge", "speech", "clips"): (10, 10, 10)})
for part in ("hearing", "voice"):
    assert hearing.gate().fingerprint(part)
PY
driftwall lint speech --strict
driftwall lint app --strict

# clippy refuses an `allow` or `expect` without a reason; this also covers the compiler's lints.
python3 -I - <<'PY'
import pathlib, re, sys
bad = []
for path in [*pathlib.Path("app").rglob("*.rs"), *pathlib.Path("speech").rglob("*.rs")]:
    text = path.read_text()
    for match in re.finditer(r"#!?\[\s*(?:allow|expect|cfg_attr[^\]]*\b(?:allow|expect))\s*\(", text):
        depth, end = 1, match.end()
        while depth and end < len(text):
            depth += {"(": 1, ")": -1}.get(text[end], 0)
            end += 1
        if not re.search(r'\breason\s*=\s*"[^"]+', text[match.end():end]):
            bad.append(f"{path}:{text[:match.start()].count(chr(10)) + 1}")
if bad:
    sys.exit("lint suppressions without a reason: " + ", ".join(bad))
PY
