//! The hearing score: what speech said about each clip of `scripts/noise-clips.py`, as written
//! down by `scripts/noise-run.py`, played through the real `Turns`, and marked against the clip's
//! right answer. `scripts/eval hearing` runs it with `DOODLE_NOISE` naming the event files, and
//! reads what it prints.
//!
//! Each clip is played twice: once while the agent waits in `listen`, and once while it says a
//! long sentence.

use std::collections::BTreeMap;
use std::io::Write;

use super::*;
use crate::domain::talk::Told;

const STEP: u64 = 20;
/// How long after a clip the clocks still run.
const AFTER_MS: u64 = 3_000;
/// The silence after the speech of a clip without noise: its own tail and the runner's pause.
const CLEAN_TAIL_MS: u64 = 3_500;
/// The right answer of a trap.
const NOTHING: &str = "nothing";

struct Clip<'a> {
    name: &'a str,
    category: &'a str,
    half: &'a str,
    answer: &'a str,
    onset_ms: Option<u64>,
    length_ms: u64,
    /// With the sound sent when each arrived.
    events: Vec<(u64, Input)>,
}

fn event(fields: &[&str]) -> Option<(u64, Input)> {
    let number = |at: usize| fields.get(at)?.parse::<u64>().ok();
    let input = match *fields.first()? {
        "talking" => Input::Talking { at_ms: number(2)? },
        "quiet" => Input::Quiet { at_ms: number(2)? },
        "heard" => Input::Heard {
            from_ms: number(2)?,
            until_ms: number(3)?,
            text: (*fields.get(6)?).to_owned(),
            sure: *fields.get(4)? == "1",
            settled: *fields.get(5)? == "1",
        },
        _ => return None,
    };
    Some((number(1)?, input))
}

fn clips(text: &str) -> Vec<Clip<'_>> {
    let mut clips: Vec<Clip<'_>> = Vec::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        if let ["clip", name, category, half, answer, onset, length] = fields.as_slice() {
            clips.push(Clip {
                name,
                category,
                half,
                answer,
                onset_ms: onset.parse().ok(),
                length_ms: length.parse().unwrap_or(0),
                events: Vec::new(),
            });
        } else if let (Some(clip), Some(found)) = (clips.last_mut(), event(&fields)) {
            clip.events.push(found);
        }
    }
    clips
}

#[derive(Default)]
struct Outcome {
    ducked_ms: Option<u64>,
    stopped_ms: Option<u64>,
    told_ms: Option<u64>,
    told: Vec<Told>,
}

impl Outcome {
    fn said(&self) -> String {
        let said: Vec<&str> = self.told.iter().filter_map(|t| t.said.as_deref()).collect();
        said.join(" ")
    }
}

fn play(clip: &Clip<'_>, talking: bool) -> Outcome {
    let mut turns = Turns::default();
    let mut outcome = Outcome::default();
    let mut clock = Clock::default();
    let mut calls = 1_u64;
    let mut listening = !talking;
    let mut events = clip.events.iter().peekable();
    let mut first = if talking {
        vec![
            Input::Say {
                call: calls,
                text: "a long sentence".to_owned(),
                draws: Draws::Nothing,
            },
            Input::Voice {
                sentence: 1,
                words: Vec::new(),
            },
        ]
    } else {
        vec![Input::Listen {
            call: calls,
            for_look: false,
        }]
    };
    let end = clip.length_ms.saturating_add(AFTER_MS);
    while clock.mic_ms <= end {
        let mut inputs = std::mem::take(&mut first);
        while let Some((_, input)) = events.next_if(|(sent, _)| *sent <= clock.mic_ms) {
            inputs.push(input.clone());
        }
        // While the agent talks it listens only once the clip is over.
        if !listening && clock.mic_ms >= clip.length_ms {
            calls = calls.saturating_add(1);
            listening = true;
            inputs.push(Input::Listen {
                call: calls,
                for_look: false,
            });
        }
        inputs.push(Input::Tick);
        for input in inputs {
            for output in turns.step(clock, input) {
                match output {
                    Output::Duck { .. } => {
                        outcome.ducked_ms.get_or_insert(clock.mic_ms);
                    }
                    Output::Stop { .. } => {
                        outcome.stopped_ms.get_or_insert(clock.mic_ms);
                    }
                    Output::Listened { told, .. } => {
                        listening = false;
                        if told.said.is_some() {
                            outcome.told_ms.get_or_insert(clock.mic_ms);
                            outcome.told.push(told);
                        }
                    }
                    _ => {}
                }
            }
        }
        clock.mic_ms = clock.mic_ms.saturating_add(STEP);
        clock.now_ms = clock.now_ms.saturating_add(STEP);
    }
    outcome
}

/// Whether the agent was told these words are doubtful.
const fn marked(told: &Told) -> bool {
    told.unsure
}

/// Words as they are compared: small letters, no punctuation, and one spelling of the few that
/// have two.
fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !(c.is_alphanumeric() || c == '\''))
        .filter(|word| !word.is_empty())
        .map(|word| match word.to_lowercase().as_str() {
            "okay" => "ok".to_owned(),
            "2nd" => "second".to_owned(),
            other => other.to_owned(),
        })
        .collect()
}

/// How many words have to be changed, added or taken away to get `right` from `got`.
fn wrong_words(right: &[String], got: &[String]) -> usize {
    let mut row: Vec<usize> = (0..=got.len()).collect();
    for (i, a) in right.iter().enumerate() {
        let mut next = vec![i.saturating_add(1)];
        for (j, b) in got.iter().enumerate() {
            let at = |v: &[usize], k: usize| v.get(k).copied().unwrap_or(usize::MAX);
            let change = at(&row, j).saturating_add(usize::from(a != b));
            let skip = at(&row, j.saturating_add(1)).saturating_add(1);
            let add = at(&next, j).saturating_add(1);
            next.push(change.min(skip).min(add));
        }
        row = next;
    }
    row.last().copied().unwrap_or(0)
}

#[derive(Default)]
struct Score {
    /// What was counted, by name. Each is a number of clips, but for the two counts of words.
    counts: BTreeMap<&'static str, u64>,
    times: BTreeMap<&'static str, Vec<u64>>,
    /// The clips that went wrong: name, how, and what the agent was told.
    bad: Vec<(String, &'static str, String)>,
}

impl Score {
    fn add(&mut self, what: &'static str, by: u64) {
        let count = self.counts.entry(what).or_default();
        *count = count.saturating_add(by);
    }

    fn time(&mut self, what: &'static str, ms: u64) {
        self.times.entry(what).or_default().push(ms);
    }

    fn fault(&mut self, clip: &Clip<'_>, what: &'static str, said: &str) {
        self.add(what, 1);
        self.bad.push((clip.name.to_owned(), what, said.to_owned()));
    }

    fn take(&mut self, clip: &Clip<'_>) {
        let quiet = play(clip, false);
        let busy = play(clip, true);
        self.add("clips", 1);
        self.add("voice_dropped", u64::from(busy.ducked_ms.is_some()));
        if clip.answer == NOTHING {
            self.trap(clip, &quiet, &busy);
        } else {
            self.speech(clip, &quiet, &busy);
        }
    }

    /// Nothing should happen.
    fn trap(&mut self, clip: &Clip<'_>, quiet: &Outcome, busy: &Outcome) {
        if busy.stopped_ms.is_some() {
            self.fault(clip, "wrongly_stopped", &busy.said());
        }
        let told: Vec<&Told> = quiet.told.iter().chain(&busy.told).collect();
        if told.is_empty() {
            return;
        }
        let said = format!("{} {}", quiet.said(), busy.said());
        if told.iter().all(|t| marked(t)) {
            self.fault(clip, "made_up_marked", said.trim());
        } else {
            self.fault(clip, "made_up", said.trim());
        }
    }

    fn speech(&mut self, clip: &Clip<'_>, quiet: &Outcome, busy: &Outcome) {
        let right = words(clip.answer);
        let said = quiet.said();
        let got = words(&said);
        self.add("words", u64::try_from(right.len()).unwrap_or(0));
        let wrong = u64::try_from(wrong_words(&right, &got)).unwrap_or(0);
        self.add("wrong_words", wrong);
        if got.is_empty() {
            self.fault(clip, "lost", "");
        } else if got != right {
            self.fault(clip, "misheard", &said);
        }
        if !got.is_empty() && quiet.told.iter().all(marked) {
            self.add("answer_marked", 1);
        }
        if quiet.told.len() > 1 {
            self.fault(clip, "split", &said);
        }
        // A nod over the agent is meant to leave it talking.
        if !matches!(right.join(" ").as_str(), "yes" | "ok") {
            match (busy.stopped_ms, clip.onset_ms) {
                (Some(at), Some(onset)) => self.time("stop_ms", at.saturating_sub(onset)),
                _ => self.fault(clip, "cut_in_missed", &busy.said()),
            }
        }
        if let (Some(at), Some(onset)) = (busy.ducked_ms, clip.onset_ms) {
            self.time("duck_ms", at.saturating_sub(onset));
        }
        if let (Some(at), "clean") = (quiet.told_ms, clip.category) {
            let spoken = clip.length_ms.saturating_sub(CLEAN_TAIL_MS);
            self.time("answer_ms", at.saturating_sub(spoken));
        }
    }
}

#[test]
#[ignore = "needs DOODLE_NOISE, the events of scripts/noise-run.py"]
fn noise() {
    let Some(paths) = option_env!("DOODLE_NOISE") else {
        return;
    };
    let text: String = paths
        .split(':')
        .filter_map(|path| std::fs::read_to_string(path).ok())
        .collect();
    let clips = clips(&text);
    assert!(!clips.is_empty(), "no clips in {paths}");
    let mut scores: BTreeMap<(&str, &str), Score> = BTreeMap::new();
    for clip in &clips {
        scores
            .entry((clip.half, clip.category))
            .or_default()
            .take(clip);
    }
    let mut out = std::io::stdout().lock();
    for ((half, category), score) in &mut scores {
        for (what, count) in &score.counts {
            assert!(writeln!(out, "score\t{half}\t{category}\t{what}\t{count}").is_ok());
        }
        for (what, times) in &mut score.times {
            times.sort_unstable();
            let middle = times.get(times.len() / 2).copied().unwrap_or(0);
            let slow = times
                .get(times.len().saturating_mul(9) / 10)
                .copied()
                .unwrap_or(0);
            assert!(writeln!(out, "score\t{half}\t{category}\t{what}\t{middle}").is_ok());
            assert!(writeln!(out, "score\t{half}\t{category}\t{what}_p90\t{slow}").is_ok());
        }
        for (name, how, said) in &score.bad {
            assert!(writeln!(out, "bad\t{half}\t{category}\t{name}\t{how}\t{said}").is_ok());
        }
    }
}
