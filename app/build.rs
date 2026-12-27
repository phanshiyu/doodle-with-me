//! Says whether the board page has been built, so it can be put into the program. Without it the
//! app still builds, and `start` says what is missing.

use std::io::Write;
use std::path::Path;

/// What is in the folder, so that a new build of the page rebuilds the program.
fn listing(folder: &Path, into: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            listing(&path, into);
        } else if let Ok(data) = entry.metadata() {
            into.push(format!(
                "{}:{}",
                entry.file_name().to_string_lossy(),
                data.len()
            ));
        }
    }
}

fn main() -> std::io::Result<()> {
    let dist = Path::new(env!("CARGO_MANIFEST_DIR")).join("../board/dist");
    let mut out = std::io::stdout().lock();
    writeln!(out, "cargo::rustc-check-cfg=cfg(page_built)")?;
    writeln!(out, "cargo::rerun-if-changed={}", dist.display())?;
    if dist.join("index.html").is_file() {
        writeln!(out, "cargo::rustc-cfg=page_built")?;
    }
    let mut files = Vec::new();
    listing(&dist, &mut files);
    files.sort();
    // A short sum of the listing: FNV-1a.
    let sum = files
        .join(",")
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |sum, byte| {
            (sum ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    writeln!(out, "cargo::rustc-env=DOODLE_PAGE={sum:x}")
}
