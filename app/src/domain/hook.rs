//! What the hook and the app say to each other, and where they meet.
//!
//! Each app with a call listens on a socket in one folder only its user can open. The app greets
//! whoever connects with the process that started it; the hook decides whether that is its own.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::page::Activity;

/// The app's first line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Greeting {
    /// The agent session the app was started for, if it was told.
    pub(crate) session: Option<String>,
    /// The process that started the app: the agent.
    pub(crate) agent: u32,
}

/// What the hook sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum FromHook {
    /// Has the person said something?
    Ask,
    /// The same, before a tool of this kind runs. `None` for a kind we have no word for.
    Using(Option<Activity>),
    /// The words were printed.
    Ack,
    /// The agent's memory of the call was cut: compacted, cleared or resumed.
    Forgot,
}

/// The app's answer to `Ask`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Answer {
    /// What the person said, or nothing.
    pub(crate) said: Option<String>,
    /// `said` is only a few words speech wasn't sure of.
    pub(crate) unsure: bool,
    /// Each finished remark by itself, when `said` joins more than one.
    #[serde(default)]
    pub(crate) each: Vec<String>,
    /// The part of the agent's last sentences that was played.
    pub(crate) heard_of_you: String,
    /// What the person did on the board, and a note about it.
    #[serde(default)]
    pub(crate) on_board: Vec<String>,
    #[serde(default)]
    pub(crate) note: Option<String>,
    /// The whole board as text, when the agent may no longer remember it.
    #[serde(default)]
    pub(crate) board: Option<String>,
    /// What a stop took back before it was drawn.
    #[serde(default)]
    pub(crate) not_drawn: Vec<String>,
    /// What their talking held up and is being drawn anyway.
    #[serde(default)]
    pub(crate) still_drawing: Vec<String>,
    /// Nothing was said, but the person is waiting: say something before this tool runs.
    #[serde(default)]
    pub(crate) say_first: bool,
    /// Sentences the words threw away before any of them was heard.
    #[serde(default)]
    pub(crate) not_said: Vec<String>,
}

/// The names of our tools. The hook never holds one back, and a test holds the list of tools to
/// these.
pub(crate) const OURS: &[&str] = &["start", "listen", "say", "plan", "look", "end"];

/// The longest line either side accepts.
pub(crate) const MOST_LINE: u64 = 1 << 20;

/// The longest socket path macOS takes, with room to spare.
pub(crate) const MOST_PATH: usize = 100;

/// The folder the sockets are in. It is under the user's own temporary folder, which the agent
/// hands to the hook and the app alike.
pub(crate) fn folder() -> PathBuf {
    let own = std::env::temp_dir().join("doodle-with-me");
    // Room for "/<pid>-<n>.sock".
    if own.as_os_str().len().saturating_add(24) <= MOST_PATH {
        own
    } else {
        PathBuf::from("/tmp/doodle-with-me")
    }
}
