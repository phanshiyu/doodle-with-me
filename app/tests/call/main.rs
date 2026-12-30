//! Whole calls with the real program: a fake speech process, a scripted page and the hook.
//!
//! This program is also the fake speech process (when the app starts it with a socket) and a fake
//! agent (`agent`), so that two agents can be told apart by their processes.

mod agent;
mod door;
mod looking;
mod mcp;
mod page;
mod scenes;
mod speech;

use std::process::ExitCode;

/// A test and its name. `None` when something it needs did not work.
type Test = (&'static str, fn() -> Option<()>);

const TESTS: &[Test] = &[
    ("a_whole_call", scenes::a_whole_call),
    ("a_second_tab_takes_over", scenes::a_second_tab_takes_over),
    ("the_board_is_seen", looking::the_board_is_seen),
    ("told_between_says", looking::told_between_says),
    (
        "names_go_again_until_they_arrive",
        looking::names_go_again_until_they_arrive,
    ),
    ("what_a_stop_takes_back", looking::what_a_stop_takes_back),
    ("tidying_without_words", looking::tidying_without_words),
    (
        "a_fresh_layout_moves_without_words",
        looking::a_fresh_layout_moves_without_words,
    ),
    (
        "speech_dies_and_a_new_call_follows",
        scenes::speech_dies_and_a_new_call_follows,
    ),
    ("two_agents_each_hear_their_own", scenes::two_agents),
    ("the_link_is_handed_over", scenes::the_link_is_handed_over),
    ("a_stop_without_words", looking::a_stop_without_words),
    ("a_signal_leaves_nothing_behind", scenes::a_signal),
    ("what_is_not_built_or_given_is_said", scenes::refusals),
    ("the_door_lets_only_an_agent_in", door::only_an_agent),
];

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.first().map(String::as_str) {
        Some("agent") => agent::run(arguments.get(1..).unwrap_or_default()),
        Some(socket) if arguments.iter().any(|a| a == "--models") => speech::run(socket),
        filter => {
            // What `cargo test -- <name>` passes.
            let wanted = filter.filter(|f| !f.starts_with('-'));
            let mut out = std::io::stdout();
            for (name, test) in TESTS {
                if wanted.is_none_or(|w| name.contains(w)) {
                    mcp::note(&mut out, &format!("test {name}"));
                    assert!(test().is_some(), "{name} could not be run");
                }
            }
            mcp::note(&mut out, "test result: ok");
        }
    }
    ExitCode::SUCCESS
}
