//! Links clang's runtime library on macOS.
//!
//! The ONNX Runtime that `ort` fetches calls `__isPlatformVersionAtLeast`. With LTO, Rust's own
//! copy of that symbol is gone before those objects ask for it, and the release link fails.

#[cfg(target_os = "macos")]
fn main() {
    use std::io::Write;
    use std::process::Command;

    let found = Command::new("clang").arg("-print-resource-dir").output();
    let Some(dir) = found
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok())
    else {
        // The link then fails and names the missing symbol.
        return;
    };
    let mut out = std::io::stdout().lock();
    // If cargo cannot be told, the build fails at the link anyway.
    writeln!(
        out,
        "cargo:rustc-link-search=native={}/lib/darwin",
        dir.trim()
    )
    .ok();
    writeln!(out, "cargo:rustc-link-lib=static=clang_rt.osx").ok();
}

#[cfg(not(target_os = "macos"))]
fn main() {}
