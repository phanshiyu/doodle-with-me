//! Words speech isn't sure of, a few of them, are no reason to refuse the agent's sentence. The
//! live calls `mumbler-1` to `-3` had the person mumble six short words after "Yes, do that.":
//! each made the next `say` fail with a cut-in, and the first sound came after 13 to 16 s.

use super::*;

fn say_call(sim: &mut Sim, call: u64, text: &str) -> Vec<Output> {
    sim.give(Input::Say {
        call,
        text: text.to_owned(),
        draws: Draws::Nothing,
    })
}

fn queued(out: &[Output]) -> bool {
    out.iter().any(|o| matches!(o, Output::Queued { .. }))
}

/// The person says a few words speech isn't sure of, and the remark is finished.
fn mumbled(sim: &mut Sim, words: &str) {
    sim.talk();
    sim.pass(300);
    sim.settle(words, false);
    sim.pass(2_000);
}

#[test]
fn a_say_is_queued_past_a_few_words_speech_is_not_sure_of() {
    let mut sim = Sim::default();
    mumbled(&mut sim, "Hem");
    let out = say_call(&mut sim, 1, "Here is the storage.");
    assert!(queued(&out), "{out:?}");
    assert_eq!(cut_in(&out), None, "{out:?}");
}

#[test]
fn the_words_stay_waiting_and_come_with_the_next_listen() {
    let mut sim = Sim::default();
    mumbled(&mut sim, "Hem");
    say_call(&mut sim, 1, "Here is the storage.");
    let told = listened(&sim.give(listen(2)));
    assert_eq!(
        told.as_ref().and_then(|t| t.said.as_deref()),
        Some("Hem"),
        "{told:?}"
    );
    assert!(told.is_some_and(|t| t.unsure));
}

#[test]
fn six_such_scraps_in_a_row_each_let_the_next_say_through() {
    let mut sim = Sim::default();
    for (call, word) in (1..).zip(["Him", "Hem", "Ham", "Hmm", "Hum", "Hem"]) {
        mumbled(&mut sim, word);
        let out = say_call(&mut sim, call, "Here is the storage.");
        assert!(queued(&out), "{word}: {out:?}");
        sim.pass(6_000);
    }
}

#[test]
fn words_speech_is_sure_of_still_cut_in() {
    let mut sim = Sim::default();
    sim.talk();
    sim.pass(300);
    sim.settle("Hem", true);
    sim.pass(2_000);
    let out = say_call(&mut sim, 1, "Here is the storage.");
    assert!(!queued(&out) && cut_in(&out).is_some(), "{out:?}");
}

#[test]
fn unsure_words_that_object_still_cut_in() {
    let mut sim = Sim::default();
    mumbled(&mut sim, "No wait");
    let out = say_call(&mut sim, 1, "Here is the storage.");
    assert!(!queued(&out) && cut_in(&out).is_some(), "{out:?}");
}

#[test]
fn unsure_words_that_are_more_than_a_scrap_still_cut_in() {
    let mut sim = Sim::default();
    mumbled(&mut sim, "the other cache for the photos near it");
    let out = say_call(&mut sim, 1, "Here is the storage.");
    assert!(!queued(&out) && cut_in(&out).is_some(), "{out:?}");
}

#[test]
fn a_scrap_after_sure_words_does_not_make_them_doubtful() {
    let mut sim = Sim::default();
    sim.remark("Add a cache.");
    mumbled(&mut sim, "Hem");
    let out = say_call(&mut sim, 1, "Here is the storage.");
    assert!(!queued(&out) && cut_in(&out).is_some(), "{out:?}");
}

#[test]
fn somebody_talking_right_now_still_holds_the_sentence_back() {
    let mut sim = Sim::default();
    mumbled(&mut sim, "Hem");
    sim.talk();
    sim.pass(300);
    sim.partial("Draw the storage over there");
    sim.pass(200);
    let out = say_call(&mut sim, 1, "Here is the storage.");
    assert!(!queued(&out), "{out:?}");
}

/// The agent is speaking, and a word speech reads the same way twice, unsure, stops it.
fn stopped_by(words: &str) -> (Sim, Vec<Output>) {
    let mut sim = Sim::default();
    say_call(&mut sim, 1, "Here is the storage.");
    sim.talk();
    sim.pass(200);
    sim.read(words, false);
    sim.pass(200);
    let out = sim.read(words, false);
    assert!(
        out.iter().any(|o| matches!(o, Output::Stop { .. })),
        "{out:?}"
    );
    let mut out = sim.settle(words, false);
    out.extend(sim.pass(2_000));
    (sim, out)
}

fn again(out: &[Output]) -> bool {
    out.iter().any(|o| matches!(o, Output::Again { .. }))
}

#[test]
fn what_a_scrap_stopped_is_said_again_and_the_scrap_is_still_told() {
    let (mut sim, out) = stopped_by("Hem");
    assert!(again(&out), "{out:?}");
    // Its drawing goes first, by itself, and doesn't wait for the voice.
    let order: Vec<&str> = out
        .iter()
        .filter_map(|o| match o {
            Output::Kept { .. } => Some("kept"),
            Output::Again { .. } => Some("again"),
            _ => None,
        })
        .collect();
    assert_eq!(order, ["kept", "again"]);
    let told = listened(&sim.give(listen(2)));
    assert!(
        told.is_some_and(|t| t.said.as_deref() == Some("Hem") && t.unsure && t.not_said.is_empty())
    );
}

#[test]
fn what_an_objection_or_a_longer_remark_stopped_is_not_said_again() {
    for words in ["No wait", "the other cache for the photos near it"] {
        let (_, out) = stopped_by(words);
        assert!(!again(&out), "{words}: {out:?}");
    }
}
