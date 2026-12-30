//! Talking stops the voice, not the drawing. What a stopped sentence was to draw is held until
//! the remark is over, then finished without a word unless the remark objected.

use super::*;

fn kept(out: &[Output]) -> Vec<(u64, u64)> {
    out.iter()
        .filter_map(|o| match o {
            Output::Kept { old, sentence } => Some((*old, *sentence)),
            _ => None,
        })
        .collect()
}

fn dropped(out: &[Output]) -> Vec<u64> {
    out.iter()
        .filter_map(|o| match o {
            Output::Dropped { sentence } => Some(*sentence),
            _ => None,
        })
        .collect()
}

fn scrapped(out: &[Output]) -> Vec<Vec<u64>> {
    out.iter()
        .filter_map(|o| match o {
            Output::Scrap { sentences } => Some(sentences.clone()),
            _ => None,
        })
        .collect()
}

/// Three sentences queued, the first half heard, and words that stop the voice. `first` is what
/// speech is sure of while they are said, `settled` how it reads the whole remark in the end.
fn stopped_saying(sim: &mut Sim, first: &str, settled: &str) -> Vec<Output> {
    sim.say(1, "First of all the queue");
    sim.say(2, "Second the worker reads from it");
    sim.say(3, "Third the worker writes it down");
    sim.give(Input::Progress {
        sentence: 1,
        played_ms: 250,
    });
    sim.talk();
    sim.pass(300);
    assert!(stopped(&sim.partial(first)));
    let mut out = sim.quiet(settled);
    out.extend(sim.pass(2_000));
    out
}

#[test]
fn a_remark_that_is_no_objection_keeps_the_drawings_in_order() {
    let mut sim = Sim::default();
    let out = stopped_saying(&mut sim, "Right so", "Right so that sounds good, go on.");
    assert_eq!(kept(&out), [(1, 4), (2, 5), (3, 6)]);
    assert_eq!(dropped(&out), Vec::<u64>::new());
    assert_eq!(again(&out), []);
    assert!(sim.turns.is_kept(4) && sim.turns.is_kept(6));
    assert!(!sim.turns.is_dead(4), "the drawing is not stopped");
    // The voice is named as never heard, as before: only the drawing is kept.
    let told = listened(&sim.give(listen(9)));
    assert_eq!(
        told.map(|t| t.not_said),
        Some(vec![
            "Second the worker reads from it".to_owned(),
            "Third the worker writes it down".to_owned()
        ])
    );
}

#[test]
fn an_objection_drops_the_drawings_as_before() {
    for said in ["No, wait, not that one.", "Hold on, that's wrong."] {
        let mut sim = Sim::default();
        let out = stopped_saying(&mut sim, "Right so", said);
        assert_eq!(kept(&out), [], "{said}");
        assert_eq!(dropped(&out), [3, 2, 1], "{said}: newest first");
        assert!(sim.turns.objected());
    }
}

#[test]
fn words_that_are_no_objection_though_they_begin_like_one_keep_them() {
    for said in ["No problem, go on.", "I don't mind, go ahead."] {
        let mut sim = Sim::default();
        let out = stopped_saying(&mut sim, "Right so", said);
        assert_eq!(kept(&out).len(), 3, "{said}");
        assert_eq!(dropped(&out), Vec::<u64>::new(), "{said}");
    }
}

#[test]
fn sure_words_that_object_take_back_the_drawing_before_the_remark_is_over() {
    let mut sim = Sim::default();
    let out = stopped_saying(&mut sim, "Right so", "Right so that is fine.");
    assert_eq!(kept(&out).len(), 3);
    // Later, while the pen is still at it, they say no.
    sim.talk();
    sim.pass(300);
    let out = sim.partial("No wait");
    assert_eq!(scrapped(&out), [vec![4, 5, 6]]);
    assert!(!sim.turns.is_kept(4));
    assert!(sim.turns.objected());
}

#[test]
fn more_talking_does_not_stop_or_duck_a_kept_drawing() {
    let mut sim = Sim::default();
    let out = stopped_saying(&mut sim, "Right so", "Right so that is fine.");
    assert_eq!(kept(&out).len(), 3);
    // Six mumbles, one after the other, each as sure words that are no objection.
    for mumble in ["Him", "Hem", "Ham", "Hmm", "Hum", "Hem"] {
        let mut out = sim.talk();
        out.extend(sim.pass(300));
        out.extend(sim.partial(mumble));
        out.extend(sim.quiet(mumble));
        out.extend(sim.pass(900));
        assert!(
            !stopped(&out) && scrapped(&out).is_empty(),
            "{mumble}: {out:?}"
        );
        assert!(
            !out.iter().any(|o| matches!(o, Output::Duck { .. })),
            "{mumble}: nothing is being said to duck"
        );
        assert!(sim.turns.is_kept(4) && sim.turns.is_kept(6), "{mumble}");
        assert!(!sim.turns.is_dead(5), "{mumble}");
    }
}

#[test]
fn a_stop_of_a_later_sentence_leaves_a_kept_drawing_alone() {
    let mut sim = Sim::default();
    stopped_saying(&mut sim, "Right so", "Right so that is fine.");
    sim.give(listen(8));
    sim.pass(100);
    // The agent says something new, and the person stops that.
    let n = sim.say(9, "And now the cache");
    assert!(n > 6);
    sim.talk();
    sim.pass(300);
    assert!(stopped(&sim.partial("Right so")));
    assert!(sim.turns.is_dead(n));
    assert!(
        !sim.turns.is_dead(4) && !sim.turns.is_dead(6),
        "kept ones go on"
    );
}

#[test]
fn the_page_playing_a_kept_drawing_ends_it() {
    let mut sim = Sim::default();
    stopped_saying(&mut sim, "Right so", "Right so that is fine.");
    sim.give(Input::Played { sentence: 5 });
    assert!(!sim.turns.is_kept(4) && !sim.turns.is_kept(5));
    assert!(sim.turns.is_kept(6));
}

#[test]
fn an_objection_stands_until_the_agent_asks_again() {
    let mut sim = Sim::default();
    stopped_saying(&mut sim, "Right so", "No, wait.");
    assert!(sim.turns.objected());
    sim.give(listen(8));
    sim.pass(100);
    // A stroke of the app's own is not the agent asking again.
    sim.give(Input::Say {
        call: u64::MAX,
        text: String::new(),
        draws: Draws::Own,
    });
    sim.pass(100);
    assert!(sim.turns.objected());
    sim.give(Input::Say {
        call: 9,
        text: "Then a stream".to_owned(),
        draws: Draws::Agent,
    });
    sim.pass(100);
    assert!(!sim.turns.objected());
}

/// A `say` with a drawing that the person's words cut in.
fn cut_in_with_a_drawing(sim: &mut Sim, said: &str) -> Vec<Output> {
    sim.give(listen(1));
    sim.talk();
    sim.pass(300);
    sim.partial(said);
    let mut out = sim.give(Input::Say {
        call: 2,
        text: "Here is the queue".to_owned(),
        draws: Draws::Agent,
    });
    out.extend(sim.quiet(said));
    out.extend(sim.pass(1_500));
    out
}

fn drawing_of(out: &[Output]) -> Option<u64> {
    out.iter().find_map(|o| match o {
        Output::CutIn { drawing, .. } => *drawing,
        _ => None,
    })
}

#[test]
fn the_drawing_of_a_say_that_was_cut_in_is_kept_unless_they_objected() {
    let mut sim = Sim::default();
    let out = cut_in_with_a_drawing(&mut sim, "Add a cache after it.");
    let number = drawing_of(&out);
    assert!(number.is_some(), "{out:?}");
    assert_eq!(
        kept(&out)
            .iter()
            .map(|(old, _)| Some(*old))
            .collect::<Vec<_>>(),
        [number]
    );
    assert_eq!(dropped(&out), Vec::<u64>::new());
}

#[test]
fn the_drawing_of_a_say_that_was_cut_in_by_an_objection_is_dropped() {
    let mut sim = Sim::default();
    let out = cut_in_with_a_drawing(&mut sim, "No, not that.");
    let number = drawing_of(&out);
    assert!(number.is_some(), "{out:?}");
    assert_eq!(kept(&out), []);
    assert_eq!(dropped(&out), [number.unwrap_or(0)]);
}

#[test]
fn a_say_with_no_drawing_that_is_cut_in_holds_nothing() {
    let mut sim = Sim::default();
    sim.give(listen(1));
    sim.talk();
    sim.pass(300);
    sim.partial("Add a cache after it.");
    let mut out = sim.give(Input::Say {
        call: 2,
        text: "Here is the queue".to_owned(),
        draws: Draws::Nothing,
    });
    out.extend(sim.quiet("Add a cache after it."));
    out.extend(sim.pass(1_500));
    assert_eq!(drawing_of(&out), None);
    assert_eq!(kept(&out), []);
    assert_eq!(dropped(&out), Vec::<u64>::new());
}

#[test]
fn a_sentence_taken_back_leaves_no_trace() {
    let mut sim = Sim::default();
    let n = {
        let out = sim.give(Input::Say {
            call: 1,
            text: "Hello there".to_owned(),
            draws: Draws::Agent,
        });
        out.iter()
            .find_map(|o| match o {
                Output::Queued { sentence, .. } => Some(*sentence),
                _ => None,
            })
            .unwrap_or(0)
    };
    assert!(n > 0);
    assert!(!sim.turns.quiet_all_round());
    sim.give(Input::Withdraw { sentence: n });
    assert!(sim.turns.quiet_all_round(), "nothing is left queued");
    // Nothing waits for its sound, and the next sentence is queued as usual.
    let out = sim.give(Input::Say {
        call: 2,
        text: "Again".to_owned(),
        draws: Draws::Nothing,
    });
    assert!(
        out.iter().any(|o| matches!(o, Output::Queued { .. })),
        "{out:?}"
    );
}
