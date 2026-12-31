//! Each rule of `docs/slice-1.md`, one at a time. The clocks move in the steps the app moves them.

use super::*;
use crate::domain::talk::Told;

const STEP: u64 = 20;

#[derive(Default)]
struct Sim {
    turns: Turns,
    clock: Clock,
    /// Where the current stretch began.
    from: u64,
    /// Everything that came out, oldest first.
    out: Vec<Output>,
}

impl Sim {
    fn give(&mut self, input: Input) -> Vec<Output> {
        let out = self.turns.step(self.clock, input);
        for output in &out {
            // As speech does: what it is told to forget is no part of its next reading.
            if let Output::Taken { until_ms } = output {
                self.from = self.from.max(*until_ms);
            }
        }
        self.out.extend(out.clone());
        out
    }

    /// Time passes with the microphone running.
    fn pass(&mut self, ms: u64) -> Vec<Output> {
        let mut out = Vec::new();
        for _ in 0..ms / STEP {
            self.clock.mic_ms = self.clock.mic_ms.saturating_add(STEP);
            self.clock.now_ms = self.clock.now_ms.saturating_add(STEP);
            out.extend(self.give(Input::Tick));
        }
        out
    }

    /// Time passes with no microphone sound.
    fn stall(&mut self, ms: u64) -> Vec<Output> {
        let mut out = Vec::new();
        for _ in 0..ms / STEP {
            self.clock.now_ms = self.clock.now_ms.saturating_add(STEP);
            out.extend(self.give(Input::Tick));
        }
        out
    }

    fn talk(&mut self) -> Vec<Output> {
        self.from = self.clock.mic_ms;
        self.give(Input::Talking { at_ms: self.from })
    }

    fn partial(&mut self, text: &str) -> Vec<Output> {
        self.read(text, true)
    }

    /// A reading of speech still going on.
    fn read(&mut self, text: &str, sure: bool) -> Vec<Output> {
        self.give(Input::Heard {
            from_ms: self.from,
            until_ms: self.clock.mic_ms,
            text: text.to_owned(),
            sure,
            settled: false,
        })
    }

    /// The person stops: speech says so 200 ms later, and the words come 100 ms after that.
    fn quiet(&mut self, text: &str) -> Vec<Output> {
        self.settle(text, true)
    }

    /// The same, when speech may not be sure.
    fn settle(&mut self, text: &str, sure: bool) -> Vec<Output> {
        let at_ms = self.clock.mic_ms;
        self.pass(200);
        let mut out = self.give(Input::Quiet { at_ms });
        out.extend(self.pass(100));
        out.extend(self.give(Input::Heard {
            from_ms: self.from,
            until_ms: at_ms,
            text: text.to_owned(),
            sure,
            settled: true,
        }));
        out
    }

    /// A whole remark, start to finish.
    fn remark(&mut self, text: &str) {
        self.talk();
        self.pass(400);
        self.quiet(text);
        self.pass(2_000);
    }

    /// Queues a sentence with a word every 100 ms.
    fn say(&mut self, call: u64, text: &str) -> u64 {
        let out = self.give(Input::Say {
            call,
            text: text.to_owned(),
            draws: Draws::Nothing,
        });
        let sentence = out.iter().find_map(|o| match o {
            Output::Queued { call: c, sentence } if *c == call => Some(*sentence),
            _ => None,
        });
        let sentence = sentence.unwrap_or(0);
        assert!(sentence > 0, "not queued: {out:?}");
        let words = text
            .split_whitespace()
            .zip(0_u64..)
            .map(|(word, i)| Word {
                text: word.to_owned(),
                start_ms: i.saturating_mul(100),
                end_ms: i.saturating_add(1).saturating_mul(100),
            })
            .collect();
        self.give(Input::Voice { sentence, words });
        sentence
    }
}

fn listened(out: &[Output]) -> Option<Told> {
    out.iter().find_map(|o| match o {
        Output::Listened { told, .. } => Some(told.clone()),
        _ => None,
    })
}

fn cut_in(out: &[Output]) -> Option<Told> {
    out.iter().find_map(|o| match o {
        Output::CutIn { told, .. } => Some(told.clone()),
        _ => None,
    })
}

/// What the answer to a hook held, if there was an answer.
fn hooked(out: &[Output]) -> Option<Vec<Told>> {
    out.iter().find_map(|o| match o {
        Output::Hooked { told, .. } => Some(told.clone().into_iter().collect()),
        _ => None,
    })
}

fn stopped(out: &[Output]) -> bool {
    out.iter().any(|o| matches!(o, Output::Stop { .. }))
}

fn listen(call: u64) -> Input {
    Input::Listen {
        call,
        for_look: false,
    }
}

fn never_heard(told: Told, sentence: &str) -> Told {
    Told {
        not_said: vec![sentence.to_owned()],
        ..told
    }
}

fn said(text: &str, heard: &str) -> Told {
    Told {
        said: Some(text.to_owned()),
        unsure: false,
        each: Vec::new(),
        heard_of_you: heard.to_owned(),
        answer_first: None,
        not_said: Vec::new(),
        unclear: false,
    }
}

#[test]
fn the_person_has_finished_after_600_ms_of_quiet() {
    let mut sim = Sim::default();
    sim.give(listen(1));
    sim.talk();
    sim.pass(500);
    sim.quiet("Add a queue");
    // 300 ms have passed since they stopped.
    assert_eq!(listened(&sim.pass(280)), None);
    assert_eq!(listened(&sim.pass(40)), Some(said("Add a queue", "")));
}

#[test]
fn a_finished_sentence_speech_is_sure_of_gets_400_ms() {
    let mut sim = Sim::default();
    sim.give(listen(1));
    sim.talk();
    sim.pass(500);
    sim.quiet("Add a queue.");
    assert_eq!(listened(&sim.pass(80)), None);
    assert_eq!(listened(&sim.pass(40)), Some(said("Add a queue.", "")));
    // A word or two may be the start of more: "No. Put a cache there."
    sim.give(listen(3));
    sim.talk();
    sim.pass(500);
    sim.quiet("No.");
    assert_eq!(listened(&sim.pass(280)), None);
    assert_eq!(listened(&sim.pass(40)), Some(said("No.", "")));
    // One it is not sure of waits as long as any other.
    sim.give(listen(2));
    sim.talk();
    sim.pass(500);
    sim.settle("Add one more queue to it.", false);
    assert_eq!(listened(&sim.pass(280)), None);
    assert!(listened(&sim.pass(40)).is_some());
}

#[test]
fn words_nobody_ends_on_get_1600_ms() {
    let mut sim = Sim::default();
    sim.give(listen(1));
    sim.talk();
    sim.pass(500);
    sim.quiet("Add a queue and,");
    assert_eq!(listened(&sim.pass(1_280)), None);
    assert!(listened(&sim.pass(40)).is_some());
}

#[test]
fn two_stretches_close_together_are_one_remark() {
    let mut sim = Sim::default();
    sim.give(listen(1));
    sim.talk();
    sim.pass(300);
    sim.quiet("Put it there.");
    sim.talk();
    sim.pass(300);
    sim.quiet("No, here.");
    assert_eq!(
        listened(&sim.pass(400)),
        Some(said("Put it there. No, here.", ""))
    );
}

#[test]
fn talking_ducks_a_talking_agent_at_once() {
    let mut sim = Sim::default();
    let n = sim.say(1, "one two three");
    assert!(sim.talk().contains(&Output::Duck { sentence: n }));
}

#[test]
fn talking_to_a_silent_agent_ducks_nothing() {
    let mut sim = Sim::default();
    let n = sim.say(1, "one");
    sim.give(Input::Played { sentence: n });
    assert!(!sim.talk().iter().any(|o| matches!(o, Output::Duck { .. })));
}

#[test]
fn a_nod_resumes_and_is_dropped() {
    for nod in [
        "mm-hm",
        "M M.",
        "Yeah.",
        "Right, right.",
        "okay",
        "I see.",
        "嗯。",
        "",
    ] {
        let mut sim = Sim::default();
        let n = sim.say(1, "one two three four five six seven eight nine");
        sim.give(listen(2));
        sim.talk();
        sim.pass(200);
        sim.partial(nod);
        sim.pass(100);
        let out = sim.quiet(nod);
        assert!(out.contains(&Output::Resume { sentence: n }), "{nod}");
        assert!(!stopped(&sim.out), "{nod}");
        assert_eq!(listened(&sim.pass(3_000)), None, "{nod}");
    }
}

#[test]
fn a_nod_after_the_agent_finished_is_an_answer() {
    let mut sim = Sim::default();
    let n = sim.say(1, "shall I");
    sim.talk();
    sim.pass(200);
    sim.give(Input::Played { sentence: n });
    sim.quiet("Yeah.");
    sim.give(listen(2));
    let told = listened(&sim.pass(600));
    assert_eq!(told, Some(said("Yeah.", "shall I")));
    assert_eq!(sim.turns.floor, Floor::Free);
}

#[test]
fn any_other_words_stop_at_the_first_heard() {
    for words in [
        "Stop", "wait", "hold on", "No.", "hello", "but why", "yeah but",
    ] {
        let mut sim = Sim::default();
        let n = sim.say(1, "one two three");
        sim.talk();
        sim.pass(300);
        assert!(
            sim.partial(words).contains(&Output::Stop { sentence: n }),
            "{words}"
        );
        assert!(sim.turns.is_dead(n));
    }
}

#[test]
fn words_that_only_show_when_settled_stop_too() {
    let mut sim = Sim::default();
    sim.say(1, "one two three");
    sim.talk();
    sim.pass(300);
    assert!(stopped(&sim.quiet("Actually, no.")));
}

#[test]
fn sound_without_words_ducks_and_gives_the_voice_back() {
    let mut sim = Sim::default();
    let n = sim.say(1, "one two three");
    assert!(sim.talk().contains(&Output::Duck { sentence: n }));
    assert_eq!(sim.pass(1_480), []);
    assert!(sim.pass(20).contains(&Output::Resume { sentence: n }));
    // The noise goes on, and nothing ever stops.
    sim.pass(20_000);
    assert!(!stopped(&sim.out));
}

#[test]
fn noise_keeps_nobody_waiting() {
    let mut sim = Sim::default();
    sim.remark("The left one.");
    sim.talk();
    sim.pass(1_500);
    sim.give(listen(1));
    assert_eq!(
        listened(&sim.out),
        Some(said("The left one.", "")),
        "{:?}",
        sim.out
    );
    sim.say(2, "one two three");
}

#[test]
fn words_over_noise_still_stop() {
    let mut sim = Sim::default();
    let n = sim.say(1, "one two three");
    sim.talk();
    sim.pass(3_000);
    assert!(sim.partial("stop").contains(&Output::Stop { sentence: n }));
}

#[test]
fn noise_is_forgotten_as_it_goes() {
    let mut sim = Sim::default();
    sim.talk();
    let out = sim.pass(10_000);
    let last = out
        .iter()
        .filter_map(|o| match o {
            Output::Taken { until_ms } => Some(*until_ms),
            _ => None,
        })
        .next_back();
    assert!(
        last.is_some_and(|until| (7_000..=8_500).contains(&until)),
        "{out:?}"
    );
}

#[test]
fn unsure_words_stop_only_when_two_readings_agree() {
    let mut sim = Sim::default();
    let n = sim.say(1, "one two three");
    sim.talk();
    sim.pass(300);
    assert!(!stopped(&sim.read("Some.", false)));
    sim.pass(300);
    assert!(!stopped(&sim.read("The.", false)));
    sim.pass(300);
    assert!(
        sim.read("The left", false)
            .contains(&Output::Stop { sentence: n })
    );
}

#[test]
fn one_unsure_reading_after_another_word_does_not_stop() {
    let mut sim = Sim::default();
    let n = sim.say(1, "one two three");
    sim.give(listen(2));
    sim.talk();
    sim.pass(300);
    let out = sim.settle("Some.", false);
    assert!(out.contains(&Output::Resume { sentence: n }), "{out:?}");
    // Said over the agent, and nothing came of it.
    assert_eq!(listened(&sim.pass(3_000)), None);
    assert!(!stopped(&sim.out));
}

#[test]
fn a_few_unsure_words_are_marked() {
    for (words, unsure) in [("Some.", true), ("Put it over there.", false)] {
        let mut sim = Sim::default();
        sim.give(listen(1));
        sim.talk();
        sim.pass(300);
        sim.settle(words, false);
        let told = listened(&sim.pass(600));
        assert_eq!(told.map(|t| t.unsure), Some(unsure), "{words}");
    }
}

#[test]
fn words_that_vanish_after_a_stop_are_never_handed_over() {
    let mut sim = Sim::default();
    sim.say(1, "one two three");
    sim.give(listen(2));
    sim.talk();
    sim.pass(300);
    assert!(stopped(&sim.partial("wait")));
    sim.quiet("");
    assert_eq!(listened(&sim.pass(5_000)), None);
    // There was nothing to hear, so the agent may carry on.
    sim.say(3, "again");
}

#[test]
fn after_a_stop_the_queue_is_dropped_and_listen_waits_for_the_end() {
    let mut sim = Sim::default();
    let first = sim.say(1, "one two three");
    let second = sim.say(2, "four five");
    sim.give(Input::Progress {
        sentence: first,
        played_ms: 100,
    });
    sim.talk();
    sim.pass(300);
    sim.partial("wait");
    assert!(sim.turns.is_dead(first) && sim.turns.is_dead(second));
    sim.give(listen(3));
    assert_eq!(listened(&sim.pass(2_000)), None, "they are still talking");
    sim.quiet("Wait, stop.");
    let told = said("Wait, stop.", "one");
    assert_eq!(
        listened(&sim.pass(600)),
        Some(never_heard(told, "four five"))
    );
}

#[test]
fn a_say_after_a_cut_in_says_nothing_and_tells_what_was_said() {
    let mut sim = Sim::default();
    sim.say(1, "one two three");
    sim.remark("No, the other one.");
    let out = sim.give(Input::Say {
        call: 2,
        text: "and".to_owned(),
        draws: Draws::Nothing,
    });
    let told = said("No, the other one.", "");
    assert_eq!(cut_in(&out), Some(never_heard(told, "one two three")));
    assert!(!out.iter().any(|o| matches!(o, Output::Queued { .. })));
    // Listening now finds nothing left.
    sim.give(listen(3));
    assert_eq!(listened(&sim.pass(3_000)), None);
}

#[test]
fn a_say_while_the_person_is_still_talking_returns_without_words() {
    let mut sim = Sim::default();
    sim.talk();
    sim.pass(300);
    sim.partial("so what I want");
    let out = sim.give(Input::Say {
        call: 1,
        text: "hello".to_owned(),
        draws: Draws::Nothing,
    });
    assert_eq!(
        cut_in(&out),
        Some(Told {
            said: None,
            unsure: false,
            each: Vec::new(),
            heard_of_you: String::new(),
            answer_first: None,
            not_said: Vec::new(),
            unclear: false,
        })
    );
}

#[test]
fn a_say_waits_out_the_last_moments_of_a_remark() {
    let mut sim = Sim::default();
    sim.talk();
    sim.pass(300);
    sim.quiet("Draw it.");
    let out = sim.give(Input::Say {
        call: 1,
        text: "sure".to_owned(),
        draws: Draws::Nothing,
    });
    assert_eq!(out, []);
    assert_eq!(cut_in(&sim.pass(400)), Some(said("Draw it.", "")));
}

#[test]
fn a_say_during_a_cough_is_queued_once_it_is_over() {
    let mut sim = Sim::default();
    sim.talk();
    sim.pass(100);
    let out = sim.give(Input::Say {
        call: 1,
        text: "hello".to_owned(),
        draws: Draws::Nothing,
    });
    assert_eq!(out, []);
    let out = sim.quiet("");
    assert!(out.iter().any(|o| matches!(o, Output::Queued { .. })));
}

#[test]
fn a_say_during_a_nod_is_queued_at_once() {
    let mut sim = Sim::default();
    sim.say(1, "one two three");
    sim.talk();
    sim.pass(200);
    sim.partial("mm-hm");
    sim.say(2, "four");
}

#[test]
fn a_hook_is_shown_the_words_and_they_go_on_its_acknowledgement() {
    let mut sim = Sim::default();
    sim.remark("Stop that.");
    let told = hooked(&sim.give(Input::HookAsks { hook: 7 }));
    assert_eq!(told, Some(vec![said("Stop that.", "")]));
    // Nothing else hands them over until then.
    let out = sim.give(listen(1));
    assert_eq!(listened(&out), None);
    let out = sim.give(Input::Say {
        call: 2,
        text: "x".to_owned(),
        draws: Draws::Nothing,
    });
    assert!(cut_in(&out).is_none() && !out.iter().any(|o| matches!(o, Output::Queued { .. })));
    assert_eq!(
        hooked(&sim.give(Input::HookAsks { hook: 8 })),
        Some(Vec::new())
    );
    let out = sim.give(Input::HookAcks { hook: 7 });
    assert!(
        out.iter().any(|o| matches!(o, Output::Queued { .. })),
        "{out:?}"
    );
    assert_eq!(listened(&sim.pass(3_000)), None, "told once");
}

#[test]
fn words_shown_to_a_dying_hook_are_kept() {
    let mut sim = Sim::default();
    sim.remark("Stop that.");
    sim.give(Input::HookAsks { hook: 7 });
    sim.give(Input::HookDies { hook: 7 });
    let out = sim.give(listen(1));
    assert_eq!(listened(&out), Some(said("Stop that.", "")));
}

#[test]
fn a_hook_that_never_answers_lets_go() {
    let mut sim = Sim::default();
    sim.remark("Stop that.");
    sim.give(Input::HookAsks { hook: 7 });
    sim.pass(2_100);
    let out = sim.give(listen(1));
    assert_eq!(listened(&out), Some(said("Stop that.", "")));
}

#[test]
fn a_hook_gets_nothing_while_listen_waits_or_while_nothing_is_finished() {
    let mut sim = Sim::default();
    assert_eq!(
        hooked(&sim.give(Input::HookAsks { hook: 1 })),
        Some(Vec::new())
    );
    sim.talk();
    sim.pass(300);
    sim.partial("hang on");
    assert_eq!(
        hooked(&sim.give(Input::HookAsks { hook: 2 })),
        Some(Vec::new())
    );
    sim.give(listen(1));
    sim.quiet("Hang on.");
    assert_eq!(
        hooked(&sim.give(Input::HookAsks { hook: 3 })),
        Some(Vec::new())
    );
}

#[test]
fn a_cancelled_listen_swallows_nothing() {
    let mut sim = Sim::default();
    sim.give(listen(1));
    sim.give(Input::Cancel { call: 1 });
    sim.remark("First.");
    let out = sim.give(listen(2));
    assert_eq!(listened(&out), Some(said("First.", "")));
    // The cancel crossed the answer: the words come back.
    sim.give(Input::Cancel { call: 2 });
    let out = sim.give(listen(3));
    assert_eq!(listened(&out), Some(said("First.", "")));
}

#[test]
fn listen_gives_up_after_90_seconds() {
    let mut sim = Sim::default();
    sim.give(listen(1));
    assert_eq!(listened(&sim.stall(89_900)), None);
    assert_eq!(
        listened(&sim.stall(200)),
        Some(Told {
            said: None,
            unsure: false,
            each: Vec::new(),
            heard_of_you: String::new(),
            answer_first: None,
            not_said: Vec::new(),
            unclear: false,
        })
    );
}

#[test]
fn a_turn_ends_when_the_microphone_stops() {
    let mut sim = Sim::default();
    sim.give(listen(1));
    sim.talk();
    sim.pass(400);
    sim.partial("Draw a box");
    let out = sim.stall(2_000);
    assert_eq!(listened(&out), Some(said("Draw a box", "")));
}

#[test]
fn a_duck_ends_when_the_microphone_stops() {
    let mut sim = Sim::default();
    let n = sim.say(1, "one two three");
    sim.talk();
    sim.pass(100);
    let out = sim.stall(2_000);
    assert!(out.contains(&Output::Resume { sentence: n }), "{out:?}");
}

#[test]
fn words_that_never_settle_are_taken_as_last_heard() {
    let mut sim = Sim::default();
    sim.give(listen(1));
    sim.talk();
    sim.pass(400);
    sim.partial("Draw it");
    sim.give(Input::Quiet {
        at_ms: sim.clock.mic_ms,
    });
    assert_eq!(listened(&sim.pass(9_000)), None);
    assert_eq!(listened(&sim.pass(1_100)), Some(said("Draw it", "")));
}

#[test]
fn a_reading_of_words_already_taken_is_not_counted_twice() {
    let mut sim = Sim::default();
    sim.remark("No.");
    sim.give(listen(1));
    let n = sim.say(2, "one two three");
    sim.talk();
    // A partial that still reaches back over the words already taken.
    sim.give(Input::Heard {
        from_ms: 0,
        until_ms: sim.clock.mic_ms,
        text: "No.".to_owned(),
        sure: true,
        settled: false,
    });
    assert!(!sim.turns.is_dead(n));
}

#[test]
fn what_was_played_is_told_in_words() {
    let mut sim = Sim::default();
    let first = sim.say(1, "the first one");
    sim.say(2, "the second one");
    sim.give(Input::Played { sentence: first });
    sim.give(Input::Progress {
        sentence: 2,
        played_ms: 150,
    });
    sim.talk();
    sim.pass(300);
    sim.partial("stop");
    sim.give(Input::Progress {
        sentence: 2,
        played_ms: 250,
    });
    sim.give(listen(3));
    sim.quiet("Stop.");
    assert_eq!(
        listened(&sim.pass(600)),
        Some(said("Stop.", "the first one the second"))
    );
}

#[test]
fn losing_the_page_stops_everything_and_says_so() {
    let mut sim = Sim::default();
    let n = sim.say(1, "one two three");
    assert!(stopped(&sim.give(Input::PageLost)));
    assert!(sim.turns.is_dead(n));
    let out = sim.give(Input::Say {
        call: 2,
        text: "x".to_owned(),
        draws: Draws::Nothing,
    });
    assert!(cut_in(&out).is_some());
}

#[test]
fn losing_speech_keeps_the_words_half_heard() {
    let mut sim = Sim::default();
    sim.talk();
    sim.pass(300);
    sim.partial("put it");
    sim.give(Input::SpeechLost);
    let out = sim.pass(700);
    sim.give(listen(1));
    assert!(out.contains(&Output::Remark {
        text: "put it".to_owned()
    }));
}

#[test]
fn a_sentence_that_cannot_be_made_is_over() {
    let mut sim = Sim::default();
    let n = sim.say(1, "one two three");
    sim.give(Input::Failed { sentence: n });
    assert!(!sim.talk().iter().any(|o| matches!(o, Output::Duck { .. })));
}

#[test]
fn sentence_numbers_only_go_up() {
    let mut sim = Sim::default();
    let a = sim.say(1, "a");
    sim.give(Input::PageLost);
    sim.give(Input::Say {
        call: 2,
        text: "told".to_owned(),
        draws: Draws::Nothing,
    });
    let b = sim.say(3, "b");
    assert!(b > a);
}

#[test]
fn words_that_come_back_while_a_hook_holds_others_are_not_acknowledged_with_them() {
    let mut sim = Sim::default();
    sim.remark("First.");
    sim.give(listen(1));
    sim.remark("Second.");
    sim.give(Input::HookAsks { hook: 7 });
    // The listen's answer and its cancel crossed.
    sim.give(Input::Cancel { call: 1 });
    sim.give(Input::HookAcks { hook: 7 });
    let out = sim.give(listen(2));
    assert_eq!(listened(&out), Some(said("First.", "")));
}

/// A reading of the whole remark, from where speech says it starts.
fn settled_from(sim: &mut Sim, from_ms: u64, text: &str) -> Vec<Output> {
    let at_ms = sim.clock.mic_ms;
    sim.pass(200);
    let mut out = sim.give(Input::Quiet { at_ms });
    out.extend(sim.give(Input::Heard {
        from_ms,
        until_ms: at_ms,
        text: text.to_owned(),
        sure: true,
        settled: true,
    }));
    out
}

fn taken(out: &[Output]) -> Vec<u64> {
    out.iter()
        .filter_map(|o| match o {
            Output::Taken { until_ms } => Some(*until_ms),
            _ => None,
        })
        .collect()
}

#[test]
fn a_later_reading_of_the_whole_remark_replaces_the_earlier_one() {
    let mut sim = Sim::default();
    sim.give(listen(1));
    sim.talk();
    sim.pass(1_000);
    let mut out = settled_from(&mut sim, 0, "Draw a box that holds in.");
    sim.pass(100);
    sim.talk();
    sim.pass(1_000);
    out.extend(settled_from(&mut sim, 0, "Draw a box that holds images."));
    assert_eq!(taken(&out), Vec::<u64>::new(), "the sound is still needed");
    let out = sim.pass(1_000);
    assert_eq!(
        listened(&out),
        Some(said("Draw a box that holds images.", ""))
    );
    assert_eq!(taken(&out).len(), 1, "and forgotten once handed on");
}

#[test]
fn a_nod_over_the_agent_is_forgotten_at_once() {
    let mut sim = Sim::default();
    sim.say(1, "one two three");
    sim.talk();
    sim.pass(300);
    let out = sim.quiet("Mm-hm.");
    assert_eq!(taken(&out).len(), 1);
}

#[test]
fn a_cough_read_along_with_earlier_words_does_not_stop_the_agent() {
    let mut sim = Sim::default();
    let n = sim.say(1, "one two three");
    sim.talk();
    sim.pass(300);
    // Too many words to be a scrap, so they are kept, though speech wasn't sure of them.
    sim.settle("maybe the other thing there", false);
    sim.pass(100);
    sim.talk();
    sim.pass(300);
    // The same words again, and surer for having been read twice.
    let out = settled_from(&mut sim, 0, "maybe the other thing there");
    assert!(!out.contains(&Output::Stop { sentence: n }), "{out:?}");
}

fn reminded(words: &str) -> Told {
    Told {
        answer_first: Some(words.to_owned()),
        ..Told::default()
    }
}

/// The person says a piece, and before it counts as finished the agent's `say` and `listen`
/// arrive, sent in one go. Then silence.
fn say_and_listen_cut_by(sim: &mut Sim, call: u64, words: &str) -> Vec<Output> {
    sim.talk();
    sim.pass(300);
    sim.quiet(words);
    let mut out = sim.give(Input::Say {
        call,
        text: "Good one.".to_owned(),
        draws: Draws::Nothing,
    });
    out.extend(sim.give(listen(call.saturating_add(1))));
    out.extend(sim.pass(2_000));
    out
}

#[test]
fn a_listen_sent_with_a_say_that_is_cut_ends_with_it() {
    let mut sim = Sim::default();
    let out = say_and_listen_cut_by(&mut sim, 1, "What happens when.");
    assert_eq!(
        cut_in(&out).and_then(|told| told.said).as_deref(),
        Some("What happens when.")
    );
    assert_eq!(listened(&out), Some(reminded("What happens when.")));
}

#[test]
fn it_does_so_for_each_of_three_pieces_in_a_row() {
    let mut sim = Sim::default();
    let pieces = ["What happens when.", "Somebody famous posts.", "Can you."];
    let mut so_far = Vec::new();
    for (call, piece) in (1..).step_by(2).zip(pieces) {
        so_far.push(piece);
        let out = say_and_listen_cut_by(&mut sim, call, piece);
        assert_eq!(listened(&out), Some(reminded(&so_far.join(" "))), "{out:?}");
    }
    // The agent answers, and listening is as usual again.
    sim.say(9, "Here is what happens.");
    assert_eq!(listened(&sim.give(listen(10))), None);
}

#[test]
fn a_later_listen_is_reminded_once_and_then_waits() {
    let mut sim = Sim::default();
    sim.talk();
    sim.pass(300);
    sim.quiet("Draw a queue.");
    sim.give(Input::Say {
        call: 1,
        text: "Sure.".to_owned(),
        draws: Draws::Nothing,
    });
    sim.pass(2_000);
    assert_eq!(
        listened(&sim.give(listen(2))),
        Some(reminded("Draw a queue."))
    );
    assert_eq!(listened(&sim.give(listen(3))), None);
}

#[test]
fn words_a_hook_or_a_look_took_are_owed_an_answer_too() {
    let mut sim = Sim::default();
    sim.remark("Use Postgres.");
    sim.give(Input::HookAsks { hook: 1 });
    sim.give(Input::HookAcks { hook: 1 });
    assert_eq!(
        listened(&sim.give(listen(2))),
        Some(reminded("Use Postgres."))
    );

    let mut sim = Sim::default();
    sim.remark("Add a cache.");
    let looked = sim.give(Input::Listen {
        call: 1,
        for_look: true,
    });
    assert_eq!(listened(&looked), Some(said("Add a cache.", "")));
    assert_eq!(
        listened(&sim.give(listen(2))),
        Some(reminded("Add a cache."))
    );
}

/// Three sentences queued, the first half heard, and a sound that reads as a word while it lasts.
fn stopped_by(sim: &mut Sim, settled: &str) -> Vec<Output> {
    sim.say(1, "First of all the queue");
    sim.say(2, "Second the worker reads from it");
    sim.say(3, "Third the worker writes it down");
    sim.give(Input::Progress {
        sentence: 1,
        played_ms: 250,
    });
    sim.talk();
    sim.pass(300);
    assert!(stopped(&sim.partial("Stop")));
    let mut out = sim.quiet(settled);
    out.extend(sim.pass(2_000));
    out
}

fn again(out: &[Output]) -> Vec<(u64, u64)> {
    out.iter()
        .filter_map(|o| match o {
            Output::Again { old, sentence, .. } => Some((*old, *sentence)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_stop_with_no_words_says_the_sentences_again() {
    let mut sim = Sim::default();
    let out = stopped_by(&mut sim, "");
    assert_eq!(again(&out), [(1, 4), (2, 5), (3, 6)]);
    assert!(!sim.turns.is_dead(4));
    assert_eq!(cut_in(&out), None);
}

#[test]
fn a_say_made_after_such_a_stop_waits_and_is_queued_behind() {
    let mut sim = Sim::default();
    sim.say(1, "First of all the queue");
    sim.talk();
    sim.pass(300);
    sim.partial("Stop");
    let mut out = sim.give(Input::Say {
        call: 2,
        text: "Then the database.".to_owned(),
        draws: Draws::Nothing,
    });
    out.extend(sim.give(Input::Say {
        call: 3,
        text: "And a cache.".to_owned(),
        draws: Draws::Nothing,
    }));
    assert_eq!(out, [], "nothing is decided yet");
    out.extend(sim.quiet(""));
    out.extend(sim.pass(200));
    let queued: Vec<u64> = out
        .iter()
        .filter_map(|o| match o {
            Output::Queued { sentence, .. } => Some(*sentence),
            _ => None,
        })
        .collect();
    assert_eq!(again(&out), [(1, 2)]);
    assert_eq!(queued, [3, 4]);
    assert_eq!(cut_in(&out), None);
}

#[test]
fn listening_noises_after_a_stop_throw_nothing_away() {
    let mut sim = Sim::default();
    let out = stopped_by(&mut sim, "Mm-hm.");
    assert_eq!(again(&out).len(), 3);
}

#[test]
fn words_throw_them_away_and_name_the_ones_never_heard() {
    let mut sim = Sim::default();
    let mut out = stopped_by(&mut sim, "Not a queue, a stream.");
    assert_eq!(again(&out), []);
    assert_eq!(
        out.iter()
            .filter(|o| matches!(o, Output::Dropped { .. }))
            .count(),
        3
    );
    out.extend(sim.give(listen(9)));
    let told = listened(&out);
    assert_eq!(
        told.as_ref().map(|t| t.heard_of_you.as_str()),
        Some("First of")
    );
    assert_eq!(
        told.map(|t| t.not_said),
        Some(vec![
            "Second the worker reads from it".to_owned(),
            "Third the worker writes it down".to_owned()
        ])
    );
}

#[test]
fn a_sentence_that_ended_before_the_stop_reached_the_page_is_not_said_twice() {
    let mut sim = Sim::default();
    sim.say(1, "First of all the queue");
    sim.talk();
    sim.pass(300);
    sim.partial("Stop");
    sim.give(Input::Played { sentence: 1 });
    let mut out = sim.quiet("");
    out.extend(sim.pass(1_000));
    assert_eq!(again(&out), []);
}

fn asked_first(out: &[Output]) -> bool {
    out.iter().any(|o| matches!(o, Output::SayFirst { .. }))
}

fn hook(sim: &mut Sim, hook: u64) -> Vec<Output> {
    sim.give(Input::HookAsks { hook })
}

#[test]
fn a_tool_call_is_held_once_to_ask_for_a_word_first() {
    let mut sim = Sim::default();
    assert!(!asked_first(&hook(&mut sim, 1)), "nobody has said anything");
    sim.give(listen(1));
    sim.remark("How does the queue work?");
    assert!(asked_first(&hook(&mut sim, 2)));
    assert!(
        !asked_first(&hook(&mut sim, 3)),
        "the tool runs the second time"
    );
    // The next remark is owed an answer again.
    sim.give(listen(4));
    sim.remark("And the database?");
    assert!(asked_first(&hook(&mut sim, 5)));
}

#[test]
fn no_tool_call_is_held_once_the_agent_has_spoken() {
    let mut sim = Sim::default();
    sim.give(listen(1));
    sim.remark("How does the queue work?");
    sim.say(2, "Let me look at the worker.");
    assert!(!asked_first(&hook(&mut sim, 3)));
}

#[test]
fn words_come_before_the_request_and_are_not_followed_by_it() {
    let mut sim = Sim::default();
    sim.give(listen(1));
    sim.remark("How does the queue work?");
    sim.remark("Actually the database.");
    let out = hook(&mut sim, 2);
    assert!(!asked_first(&out), "their words go first");
    assert!(
        out.iter()
            .any(|o| matches!(o, Output::Hooked { told: Some(_), .. }))
    );
    sim.give(Input::HookAcks { hook: 2 });
    assert!(!asked_first(&hook(&mut sim, 3)), "never twice in a row");
}

#[test]
fn no_tool_call_is_held_while_the_person_is_talking() {
    let mut sim = Sim::default();
    sim.give(listen(1));
    sim.remark("How does the queue work?");
    sim.talk();
    sim.pass(300);
    sim.partial("and also");
    assert!(!asked_first(&hook(&mut sim, 2)));
}

#[test]
fn a_silent_drawing_that_words_throw_away_is_not_named_as_unheard() {
    let mut sim = Sim::default();
    sim.say(1, "one two three");
    sim.say(2, "");
    sim.remark("No, the other one.");
    let out = sim.give(Input::Say {
        call: 3,
        text: "and".to_owned(),
        draws: Draws::Nothing,
    });
    let told = cut_in(&out).map(|told| told.not_said);
    assert_eq!(told, Some(vec!["one two three".to_owned()]));
}

#[test]
fn drawing_without_a_word_is_not_an_answer() {
    let mut sim = Sim::default();
    sim.give(listen(1));
    sim.remark("How does the queue work?");
    let drawn = sim.say(2, "");
    // While it is still being drawn nothing is held.
    sim.give(Input::Played { sentence: drawn });
    assert!(asked_first(&hook(&mut sim, 3)));
}

/// The agent asks `question`, it is played to the end, and then comes a sound nobody can make out.
fn mumbled_after(sim: &mut Sim, call: u64, question: &str) -> Option<bool> {
    let sentence = sim.say(call, question);
    sim.give(Input::Played { sentence });
    sim.give(listen(call.saturating_add(1)));
    sim.talk();
    sim.pass(400);
    let mut out = sim.quiet("");
    out.extend(sim.give(Input::Unclear));
    out.extend(sim.pass(1_000));
    listened(&out).map(|told| told.unclear)
}

#[test]
fn a_sound_after_a_question_is_told_once_in_a_row() {
    let mut sim = Sim::default();
    assert_eq!(
        mumbled_after(&mut sim, 1, "Shall I add a cache?"),
        Some(true)
    );
    assert_eq!(mumbled_after(&mut sim, 3, "Was that a yes?"), None);
    // After real words it is mentioned again.
    sim.remark("Yes, please.");
    assert_eq!(mumbled_after(&mut sim, 5, "And a queue?"), Some(true));
}

#[test]
fn a_sound_that_answers_no_question_is_not_mentioned() {
    let mut sim = Sim::default();
    assert_eq!(mumbled_after(&mut sim, 1, "This is the queue."), None);
}

/// Queues a sentence and lets the person hear the start of it.
fn sounding(sim: &mut Sim, call: u64, text: &str) -> u64 {
    let sentence = sim.say(call, text);
    sim.give(Input::Progress {
        sentence,
        played_ms: 100,
    });
    sentence
}

#[test]
fn a_yes_over_the_last_question_is_an_answer() {
    for yes in ["Yes.", "yeah", "yep", "okay", "Ok.", "Right.", "mm, yes"] {
        let mut sim = Sim::default();
        let n = sounding(&mut sim, 1, "Shall I add a cache?");
        sim.give(listen(2));
        sim.remark(yes);
        assert!(!stopped(&sim.out), "{yes}");
        // The question is heard to its end before the answer is handed over.
        assert_eq!(listened(&sim.out), None, "{yes}");
        let out = sim.give(Input::Played { sentence: n });
        assert_eq!(
            listened(&out),
            Some(said(yes, "Shall I add a cache?")),
            "{yes}"
        );
    }
}

#[test]
fn other_nods_over_a_question_are_dropped() {
    for (sentence, nod) in [
        ("Shall I add a cache?", "mm-hm"),
        ("Shall I add a cache?", "I see"),
        ("I will add a cache.", "yes"),
    ] {
        let mut sim = Sim::default();
        let n = sounding(&mut sim, 1, sentence);
        sim.remark(nod);
        sim.give(Input::Played { sentence: n });
        sim.give(listen(2));
        assert_eq!(listened(&sim.pass(3_000)), None, "{sentence} {nod}");
    }
}

#[test]
fn a_yes_over_a_question_with_more_behind_it_is_dropped() {
    let mut sim = Sim::default();
    let first = sounding(&mut sim, 1, "Shall I add a cache?");
    let second = sim.say(2, "It sits here.");
    sim.remark("yes");
    sim.give(Input::Played { sentence: first });
    sim.give(Input::Played { sentence: second });
    sim.give(listen(3));
    assert_eq!(listened(&sim.pass(3_000)), None);
}

#[test]
fn a_yes_before_a_question_is_heard_is_dropped() {
    let mut sim = Sim::default();
    let n = sim.say(1, "Shall I add a cache?");
    sim.remark("yes");
    sim.give(Input::Played { sentence: n });
    sim.give(listen(2));
    assert_eq!(listened(&sim.pass(3_000)), None);
}

#[test]
fn a_hook_waits_for_the_question_to_end_too() {
    let mut sim = Sim::default();
    let n = sounding(&mut sim, 1, "Shall I add a cache?");
    sim.remark("yes");
    let out = sim.give(Input::HookAsks { hook: 1 });
    assert_eq!(hooked(&out), Some(Vec::new()));
    sim.give(Input::Played { sentence: n });
    let out = sim.give(Input::HookAsks { hook: 2 });
    let told = hooked(&out).unwrap_or_default();
    assert_eq!(told.first().and_then(|t| t.said.as_deref()), Some("yes"));
}

#[test]
fn a_yes_then_more_words_stops_the_question() {
    let mut sim = Sim::default();
    sounding(&mut sim, 1, "Shall I add a cache?");
    sim.talk();
    sim.pass(200);
    sim.partial("Yes.");
    assert!(!stopped(&sim.out));
    sim.partial("Yes, and a queue.");
    assert!(stopped(&sim.out));
    sim.quiet("Yes, and a queue.");
    sim.give(listen(2));
    let told = listened(&sim.pass(2_000)).and_then(|t| t.said);
    assert_eq!(told.as_deref(), Some("Yes, and a queue."));
}

#[test]
fn a_yes_then_a_real_cut_in_keeps_both() {
    let mut sim = Sim::default();
    sounding(&mut sim, 1, "Shall I add a cache?");
    sim.remark("yes");
    sim.talk();
    sim.pass(200);
    sim.partial("Wait, not there.");
    assert!(stopped(&sim.out));
    sim.quiet("Wait, not there.");
    sim.give(listen(2));
    let told = listened(&sim.pass(2_000)).and_then(|t| t.said);
    assert_eq!(told.as_deref(), Some("yes Wait, not there."));
}

#[test]
fn an_unsure_yes_over_a_question_arrives_as_unsure() {
    let mut sim = Sim::default();
    let n = sounding(&mut sim, 1, "Shall I add a cache?");
    sim.talk();
    sim.pass(200);
    sim.settle("Yes.", false);
    sim.pass(2_000);
    sim.give(Input::Played { sentence: n });
    let told = listened(&sim.give(listen(2)));
    assert_eq!(
        told.map(|t| (t.said, t.unsure)),
        Some((Some("Yes.".to_owned()), true))
    );
}

#[test]
fn a_say_past_the_most_waiting_is_not_queued_and_is_not_a_cut_in() {
    let mut sim = Sim::default();
    sim.talk();
    sim.pass(200);
    // Unsure words: every `say` waits to hear what they are.
    sim.read("hang on a moment", false);
    for call in 1..=16_u64 {
        let out = sim.give(Input::Say {
            call,
            text: "And then.".to_owned(),
            draws: Draws::Nothing,
        });
        assert_eq!(cut_in(&out), None, "{call}");
    }
    let out = sim.give(Input::Say {
        call: 17,
        text: "And then.".to_owned(),
        draws: Draws::Nothing,
    });
    assert!(out.contains(&Output::Full { call: 17 }), "{out:?}");
    assert_eq!(cut_in(&out), None);
}

mod doubt;
mod each;
mod keeping;
mod unread;
