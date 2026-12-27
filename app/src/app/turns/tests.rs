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
        self.give(Input::Heard {
            from_ms: self.from,
            until_ms: self.clock.mic_ms,
            text: text.to_owned(),
            settled: false,
        })
    }

    /// The person stops: speech says so 200 ms later, and the words come 100 ms after that.
    fn quiet(&mut self, text: &str) -> Vec<Output> {
        let at_ms = self.clock.mic_ms;
        self.pass(200);
        let mut out = self.give(Input::Quiet { at_ms });
        out.extend(self.pass(100));
        out.extend(self.give(Input::Heard {
            from_ms: self.from,
            until_ms: at_ms,
            text: text.to_owned(),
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

fn said(text: &str, heard: &str) -> Told {
    Told {
        said: Some(text.to_owned()),
        heard_of_you: heard.to_owned(),
    }
}

#[test]
fn the_person_has_finished_after_600_ms_of_quiet() {
    let mut sim = Sim::default();
    sim.give(Input::Listen { call: 1 });
    sim.talk();
    sim.pass(500);
    sim.quiet("Add a queue.");
    // 300 ms have passed since they stopped.
    assert_eq!(listened(&sim.pass(280)), None);
    assert_eq!(listened(&sim.pass(40)), Some(said("Add a queue.", "")));
}

#[test]
fn words_nobody_ends_on_get_1600_ms() {
    let mut sim = Sim::default();
    sim.give(Input::Listen { call: 1 });
    sim.talk();
    sim.pass(500);
    sim.quiet("Add a queue and,");
    assert_eq!(listened(&sim.pass(1_280)), None);
    assert!(listened(&sim.pass(40)).is_some());
}

#[test]
fn two_stretches_close_together_are_one_remark() {
    let mut sim = Sim::default();
    sim.give(Input::Listen { call: 1 });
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
        sim.give(Input::Listen { call: 2 });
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
    sim.give(Input::Listen { call: 2 });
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
fn steady_speech_with_no_words_stops_at_700_ms() {
    let mut sim = Sim::default();
    sim.say(1, "one two three");
    sim.talk();
    assert!(!stopped(&sim.pass(680)));
    assert!(stopped(&sim.pass(20)));
}

#[test]
fn a_long_nod_is_not_stopped_for_lasting() {
    let mut sim = Sim::default();
    sim.say(1, "one two three");
    sim.talk();
    sim.pass(300);
    sim.partial("mm-hm");
    assert!(!stopped(&sim.pass(2_000)));
}

#[test]
fn a_noise_that_stops_the_agent_is_still_told() {
    let mut sim = Sim::default();
    sim.say(1, "one two three");
    sim.give(Input::Progress {
        sentence: 1,
        played_ms: 210,
    });
    sim.talk();
    sim.pass(900);
    sim.quiet("");
    sim.pass(1_000);
    let told = cut_in(&sim.give(Input::Say {
        call: 2,
        text: "and".to_owned(),
    }));
    assert_eq!(
        told,
        Some(Told {
            said: None,
            heard_of_you: "one two".to_owned()
        })
    );
    // Told once, so the next sentence goes out.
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
    sim.give(Input::Listen { call: 3 });
    assert_eq!(listened(&sim.pass(2_000)), None, "they are still talking");
    sim.quiet("Wait, stop.");
    assert_eq!(listened(&sim.pass(600)), Some(said("Wait, stop.", "one")));
}

#[test]
fn a_say_after_a_cut_in_says_nothing_and_tells_what_was_said() {
    let mut sim = Sim::default();
    sim.say(1, "one two three");
    sim.remark("No, the other one.");
    let out = sim.give(Input::Say {
        call: 2,
        text: "and".to_owned(),
    });
    assert_eq!(cut_in(&out), Some(said("No, the other one.", "")));
    assert!(!out.iter().any(|o| matches!(o, Output::Queued { .. })));
    // Listening now finds nothing left.
    sim.give(Input::Listen { call: 3 });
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
    });
    assert_eq!(
        cut_in(&out),
        Some(Told {
            said: None,
            heard_of_you: String::new()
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
    let out = sim.give(Input::Listen { call: 1 });
    assert_eq!(listened(&out), None);
    let out = sim.give(Input::Say {
        call: 2,
        text: "x".to_owned(),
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
    let out = sim.give(Input::Listen { call: 1 });
    assert_eq!(listened(&out), Some(said("Stop that.", "")));
}

#[test]
fn a_hook_that_never_answers_lets_go() {
    let mut sim = Sim::default();
    sim.remark("Stop that.");
    sim.give(Input::HookAsks { hook: 7 });
    sim.pass(2_100);
    let out = sim.give(Input::Listen { call: 1 });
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
    sim.give(Input::Listen { call: 1 });
    sim.quiet("Hang on.");
    assert_eq!(
        hooked(&sim.give(Input::HookAsks { hook: 3 })),
        Some(Vec::new())
    );
}

#[test]
fn a_cancelled_listen_swallows_nothing() {
    let mut sim = Sim::default();
    sim.give(Input::Listen { call: 1 });
    sim.give(Input::Cancel { call: 1 });
    sim.remark("First.");
    let out = sim.give(Input::Listen { call: 2 });
    assert_eq!(listened(&out), Some(said("First.", "")));
    // The cancel crossed the answer: the words come back.
    sim.give(Input::Cancel { call: 2 });
    let out = sim.give(Input::Listen { call: 3 });
    assert_eq!(listened(&out), Some(said("First.", "")));
}

#[test]
fn listen_gives_up_after_90_seconds() {
    let mut sim = Sim::default();
    sim.give(Input::Listen { call: 1 });
    assert_eq!(listened(&sim.stall(89_900)), None);
    assert_eq!(
        listened(&sim.stall(200)),
        Some(Told {
            said: None,
            heard_of_you: String::new()
        })
    );
}

#[test]
fn a_turn_ends_when_the_microphone_stops() {
    let mut sim = Sim::default();
    sim.give(Input::Listen { call: 1 });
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
    sim.give(Input::Listen { call: 1 });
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
    sim.give(Input::Listen { call: 1 });
    let n = sim.say(2, "one two three");
    sim.talk();
    // A partial that still reaches back over the words already taken.
    sim.give(Input::Heard {
        from_ms: 0,
        until_ms: sim.clock.mic_ms,
        text: "No.".to_owned(),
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
    sim.give(Input::Listen { call: 3 });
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
    sim.give(Input::Listen { call: 1 });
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
    });
    let b = sim.say(3, "b");
    assert!(b > a);
}

#[test]
fn words_that_come_back_while_a_hook_holds_others_are_not_acknowledged_with_them() {
    let mut sim = Sim::default();
    sim.remark("First.");
    sim.give(Input::Listen { call: 1 });
    sim.remark("Second.");
    sim.give(Input::HookAsks { hook: 7 });
    // The listen's answer and its cancel crossed.
    sim.give(Input::Cancel { call: 1 });
    sim.give(Input::HookAcks { hook: 7 });
    let out = sim.give(Input::Listen { call: 2 });
    assert_eq!(listened(&out), Some(said("First.", "")));
}
