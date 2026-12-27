//! What passes between the agent's tools and the call.

use super::page::Colour;

/// A box as the agent asks for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Want {
    pub(crate) label: String,
    pub(crate) colour: Colour,
    pub(crate) right_of: Option<String>,
    pub(crate) on_word: Option<String>,
}

/// What a waiting `say`, `listen` or hook is told about the person.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Told {
    pub(crate) said: Option<String>,
    /// `said` is only a few words speech wasn't sure of.
    pub(crate) unsure: bool,
    /// The part of the agent's last sentences that was really played.
    pub(crate) heard_of_you: String,
}
