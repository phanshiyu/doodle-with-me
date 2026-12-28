//! Claude Code, as far as setup needs it: where it keeps things, and its own command for adding a
//! server. Its `settings.json` is edited by hand, as there is no command for hooks.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Deserialize;

pub(super) const SERVER: &str = "doodle-with-me";

/// Where Claude Code is and keeps its files.
#[derive(Debug, Clone)]
pub(super) struct Claude {
    pub(super) program: OsString,
    /// `~/.claude`, or the folder `CLAUDE_CONFIG_DIR` names.
    pub(super) folder: PathBuf,
    /// Where `claude mcp add --scope user` writes.
    pub(super) state: PathBuf,
}

/// The server Claude Code has under our name.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub(super) struct Server {
    #[serde(default)]
    pub(super) command: String,
    #[serde(default)]
    pub(super) args: Vec<String>,
    /// Set instead of a command for a server that has an address.
    #[serde(default)]
    pub(super) url: String,
    #[serde(default)]
    pub(super) headers: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct State {
    #[serde(default, rename = "mcpServers")]
    servers: BTreeMap<String, serde_json::Value>,
}

impl Claude {
    pub(super) fn at(home: &Path, config: Option<PathBuf>) -> Self {
        let folder = config.clone().unwrap_or_else(|| home.join(".claude"));
        let state =
            config.map_or_else(|| home.join(".claude.json"), |dir| dir.join(".claude.json"));
        // Found on the path, or where its own installer puts it.
        let program = [".local/bin/claude", ".claude/local/claude"]
            .iter()
            .map(|place| home.join(place))
            .find(|place| place.is_file())
            .filter(|_| !on_path("claude"))
            .map_or_else(|| OsString::from("claude"), PathBuf::into_os_string);
        Self {
            program,
            folder,
            state,
        }
    }

    pub(super) fn settings(&self) -> PathBuf {
        self.folder.join("settings.json")
    }

    pub(super) fn skill(&self) -> PathBuf {
        self.folder.join("skills").join(SERVER).join("SKILL.md")
    }

    fn run(&self, arguments: &[&OsStr]) -> Result<String, String> {
        let output = Command::new(&self.program)
            .args(arguments)
            .stdin(Stdio::null())
            .output()
            .map_err(|error| format!("`claude` could not be run: {error}"))?;
        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
        } else {
            Err(format!(
                "`claude` said no: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ))
        }
    }

    pub(super) fn version(&self) -> Result<String, String> {
        self.run(&[OsStr::new("--version")])
    }

    /// The user's server of our name, if there is one.
    pub(super) fn server(&self) -> Result<Option<Server>, String> {
        let text = super::files::read(&self.state)
            .map_err(|error| format!("cannot read {}: {error}", self.state.display()))?;
        let Some(text) = text else { return Ok(None) };
        let mut state: State = serde_json::from_str(&text)
            .map_err(|_| format!("{} is not whole JSON", self.state.display()))?;
        Ok(state
            .servers
            .remove(SERVER)
            .map(|value| serde_json::from_value(value).unwrap_or_default()))
    }

    pub(super) fn add_server(&self, server: &Server) -> Result<(), String> {
        if !server.url.is_empty() {
            let headers: Vec<String> = server
                .headers
                .iter()
                .map(|(name, value)| format!("{name}: {value}"))
                .collect();
            let mut arguments = vec!["mcp", "add", "--scope", "user", "--transport", "http"];
            arguments.extend([SERVER, server.url.as_str()]);
            arguments.extend(
                headers
                    .iter()
                    .flat_map(|header| ["--header", header.as_str()]),
            );
            let arguments: Vec<&OsStr> = arguments.into_iter().map(OsStr::new).collect();
            return self.run(&arguments).map(drop);
        }
        let mut arguments: Vec<&OsStr> = ["mcp", "add", "--scope", "user", SERVER, "--"]
            .iter()
            .map(OsStr::new)
            .collect();
        arguments.push(OsStr::new(&server.command));
        arguments.extend(server.args.iter().map(OsStr::new));
        self.run(&arguments).map(drop)
    }

    pub(super) fn remove_server(&self) -> Result<(), String> {
        let arguments = ["mcp", "remove", "--scope", "user", SERVER].map(OsStr::new);
        self.run(&arguments).map(drop)
    }
}

/// Whether a program of this name is on the path.
pub(super) fn on_path(name: &str) -> bool {
    Command::new("/usr/bin/which")
        .arg(name)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}
