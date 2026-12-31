//! A `say` written before the agent could read the words that just went out is no answer to
//! them. The live call `big-3` sent `say`, `say` and `listen` together: the second `say` was
//! queued, cleared what was owed, and the person was ignored for 38 s.

use super::*;

fn say_with(sim: &mut Sim, call: u64, text: &str, draws: Draws) -> Vec<Output> {
    sim.give(Input::Say {
        call,
        text: text.to_owned(),
        draws,
    })
}

fn cut_ins(out: &[Output]) -> Vec<(u64, Option<String>, Option<u64>)> {
    out.iter()
        .filter_map(|o| match o {
            Output::CutIn {
                call,
                told,
                drawing,
            } => Some((*call, told.said.clone(), *drawing)),
            _ => None,
        })
        .collect()
}

fn queued(out: &[Output]) -> Vec<u64> {
    out.iter()
        .filter_map(|o| match o {
            Output::Queued { call, .. } => Some(*call),
            _ => None,
        })
        .collect()
}

/// The person says a piece, and the agent's `say`, a second `say` and `listen` arrive together.
fn batch(sim: &mut Sim, words: &str, second: Draws) -> Vec<Output> {
    sim.talk();
    sim.pass(300);
    sim.quiet(words);
    let mut out = say_with(sim, 1, "Not there yet.", Draws::Nothing);
    out.extend(say_with(sim, 2, "What will it be used for?", second));
    out.extend(sim.give(listen(3)));
    out.extend(sim.pass(2_000));
    out
}

#[test]
fn a_second_say_sent_with_the_first_is_cut_in_without_the_words() {
    let mut sim = Sim::default();
    let out = batch(&mut sim, "Where is the queue.", Draws::Nothing);
    assert_eq!(
        cut_ins(&out),
        vec![
            (1, Some("Where is the queue.".to_owned()), None),
            (2, None, None)
        ],
        "{out:?}"
    );
    assert_eq!(queued(&out), Vec::<u64>::new(), "{out:?}");
}

#[test]
fn the_listen_in_the_same_batch_ends_at_once_asking_for_the_answer() {
    let mut sim = Sim::default();
    let out = batch(&mut sim, "Where is the queue.", Draws::Nothing);
    assert_eq!(
        listened(&out),
        Some(reminded("Where is the queue.")),
        "{out:?}"
    );
}

#[test]
fn its_drawing_is_held_as_the_first_ones_is() {
    let mut sim = Sim::default();
    let out = batch(&mut sim, "Where is the queue.", Draws::Agent);
    let drawings: Vec<Option<u64>> = cut_ins(&out).iter().map(|(_, _, d)| *d).collect();
    assert_eq!(drawings.len(), 2, "{out:?}");
    assert_eq!(drawings.first(), Some(&None), "{out:?}");
    assert!(drawings.get(1).is_some_and(Option::is_some), "{out:?}");
}

#[test]
fn it_clears_nothing_so_a_later_listen_is_not_reminded_twice() {
    let mut sim = Sim::default();
    batch(&mut sim, "Where is the queue.", Draws::Nothing);
    // The words are still owed, and the one reminder was already given to the listen.
    assert_eq!(listened(&sim.give(listen(4))), None);
    // A sentence written after reading them is the answer, 800 ms or more later.
    sim.pass(1_000);
    let out = say_with(
        &mut sim,
        5,
        "It sits between the upload and the worker.",
        Draws::Nothing,
    );
    assert_eq!(queued(&out), vec![5], "{out:?}");
}

#[test]
fn a_say_written_long_after_the_words_went_out_is_queued_and_answers_them() {
    let mut sim = Sim::default();
    sim.remark("Where is the queue.");
    let out = say_with(&mut sim, 1, "Not there yet.", Draws::Nothing);
    assert_eq!(cut_ins(&out).len(), 1, "{out:?}");
    sim.pass(1_300);
    let out = say_with(&mut sim, 2, "It is the box on the right.", Draws::Nothing);
    assert_eq!(queued(&out), vec![2], "{out:?}");
    // That was the answer: the next listen waits.
    assert_eq!(listened(&sim.give(listen(3))), None);
}

#[test]
fn the_apps_own_strokes_are_never_early() {
    let mut sim = Sim::default();
    sim.remark("Where is the queue.");
    say_with(&mut sim, 1, "Not there yet.", Draws::Nothing);
    let out = say_with(&mut sim, u64::MAX, "", Draws::Own);
    assert_eq!(queued(&out), vec![u64::MAX], "{out:?}");
}
