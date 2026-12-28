//! Who is at the other end of a connection on this computer: which process, and in which folder.
//! `lsof` says so, which comes with macOS and shows only the user's own processes.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::Stdio;

use tokio::process::Command;

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Caller {
    pub(super) process: u32,
    pub(super) folder: PathBuf,
}

async fn lsof(arguments: &[&str]) -> Option<String> {
    let output = Command::new("/usr/sbin/lsof")
        .args(arguments)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .await
        .ok()?;
    String::from_utf8(output.stdout).ok()
}

/// The process whose own end of a connection is `peer`. Ours has it the other way round.
fn owner(listed: &str, peer: SocketAddr) -> Option<u32> {
    let end = format!("n{peer}->");
    let mut process = None;
    for line in listed.lines() {
        if let Some(number) = line.strip_prefix('p') {
            process = number.parse().ok();
        } else if line.starts_with(&end) {
            return process;
        }
    }
    None
}

pub(super) async fn at(peer: SocketAddr) -> Option<Caller> {
    let port = format!("-iTCP:{}", peer.port());
    let process = owner(&lsof(&["-nP", "-a", &port, "-Fpn"]).await?, peer)?;
    let number = process.to_string();
    let listed = lsof(&["-a", "-p", &number, "-d", "cwd", "-Fn"]).await?;
    let folder = listed.lines().find_map(|line| line.strip_prefix('n'))?;
    let folder = PathBuf::from(folder);
    folder.is_dir().then_some(Caller { process, folder })
}

/// Whether the process is still there. In doubt it is.
pub(super) async fn runs(process: u32) -> bool {
    Command::new("/bin/ps")
        .args(["-o", "pid=", "-p", &process.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await
        .map_or(true, |status| status.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_caller_is_the_process_at_the_other_end() {
        let listed = "p10\nf7\nn127.0.0.1:47470->127.0.0.1:50001\np22\nf9\nn127.0.0.1:50001->127.0.0.1:47470\n";
        assert_eq!(
            owner(listed, SocketAddr::from(([127, 0, 0, 1], 50001))),
            Some(22)
        );
        assert_eq!(
            owner(listed, SocketAddr::from(([127, 0, 0, 1], 5000))),
            None
        );
    }
}
