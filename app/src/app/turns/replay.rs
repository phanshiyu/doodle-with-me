//! The noise measurement: what speech said about each clip of `scripts/noise-clips.py`, as written
//! down by `scripts/noise-run.py`, played through the real `Turns`, and counted.
//!
//! `DOODLE_NOISE=<events> cargo test -p doodle-with-me -- --ignored noise --nocapture`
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

struct Clip<'a> {
    category: &'a str,
    half: &'a str,
    expected: &'a str,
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
        if let ["clip", _, category, half, expected, onset, length] = fields.as_slice() {
            clips.push(Clip {
                category,
                half,
                expected,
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
    ducked: bool,
    stopped_ms: Option<u64>,
    told: Vec<Told>,
    ducked_ms: Option<u64>,
    told_ms: Option<u64>,
}

fn play(clip: &Clip<'_>, talking: bool) -> Outcome {
    let mut turns = Turns::default();
    let mut outcome = Outcome::default();
    let mut clock = Clock::default();
    let mut calls = 1;
    let mut listening = !talking;
    let mut events = clip.events.iter().peekable();
    let mut first = if talking {
        vec![
            Input::Say {
                call: calls,
                text: "a long sentence".to_owned(),
            },
            Input::Voice {
                sentence: 1,
                words: Vec::new(),
            },
        ]
    } else {
        vec![Input::Listen { call: calls }]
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
            inputs.push(Input::Listen { call: calls });
        }
        inputs.push(Input::Tick);
        for input in inputs {
            for output in turns.step(clock, input) {
                match output {
                    Output::Duck { .. } => {
                        outcome.ducked = true;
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
fn marked(told: &Told) -> bool {
    told.unsure
}

#[derive(Default)]
struct Counts {
    clips: u32,
    ducked: u32,
    stopped: u32,
    /// Reached the agent: marked, unmarked, and with no words at all.
    marked: u32,
    unmarked: u32,
    empty: u32,
    /// The same, for what was said over the agent.
    over_marked: u32,
    over_unmarked: u32,
    over_empty: u32,
    /// Speech that never reached the agent, or reached it as other words.
    lost: u32,
    misheard: u32,
    /// Speech over the agent that should have stopped it and didn't.
    not_stopped: u32,
    stop_ms: Vec<u64>,
    /// From the first sound of speech over the agent to the duck, and from its last sound to the
    /// words reaching a waiting agent. Only clips without noise have a known last sound.
    duck_ms: Vec<u64>,
    answer_ms: Vec<u64>,
}

impl Counts {
    fn take(&mut self, clip: &Clip<'_>) {
        self.clips = self.clips.saturating_add(1);
        let quiet = play(clip, false);
        let busy = play(clip, true);
        self.ducked = self.ducked.saturating_add(u32::from(busy.ducked));
        self.stopped = self
            .stopped
            .saturating_add(u32::from(busy.stopped_ms.is_some()));
        let kind = |outcome: &Outcome| {
            let said: Vec<&Told> = outcome.told.iter().collect();
            if said.is_empty() {
                (0, 0, 0)
            } else if said
                .iter()
                .all(|told| told.said.as_deref().unwrap_or("").is_empty())
            {
                (0, 0, 1)
            } else if said.iter().all(|told| marked(told)) {
                (1, 0, 0)
            } else {
                (0, 1, 0)
            }
        };
        let (m, u, e) = kind(&quiet);
        self.marked = self.marked.saturating_add(m);
        self.unmarked = self.unmarked.saturating_add(u);
        self.empty = self.empty.saturating_add(e);
        let (m, u, e) = kind(&busy);
        self.over_marked = self.over_marked.saturating_add(m);
        self.over_unmarked = self.over_unmarked.saturating_add(u);
        self.over_empty = self.over_empty.saturating_add(e);
        if clip.expected.is_empty() {
            return;
        }
        if let (Some(at), Some(onset)) = (busy.ducked_ms, clip.onset_ms) {
            self.duck_ms.push(at.saturating_sub(onset));
        }
        // A clip without noise ends 3.5 s after its speech: its own tail and the runner's pause.
        if let (Some(at), "clean") = (quiet.told_ms, clip.category) {
            self.answer_ms
                .push(at.saturating_sub(clip.length_ms.saturating_sub(3_500)));
        }
        let words: String = quiet
            .told
            .iter()
            .filter_map(|told| told.said.as_deref())
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        if words.trim().is_empty() {
            self.lost = self.lost.saturating_add(1);
        } else if !words.contains(clip.expected) {
            self.misheard = self.misheard.saturating_add(1);
        }
        // A nod over the agent is meant to leave it talking.
        if !["yes", "ok"].contains(&clip.expected) {
            match (busy.stopped_ms, clip.onset_ms) {
                (Some(at), Some(onset)) => self.stop_ms.push(at.saturating_sub(onset)),
                _ => self.not_stopped = self.not_stopped.saturating_add(1),
            }
        }
    }

    fn line(&mut self, name: &str) -> String {
        self.stop_ms.sort_unstable();
        self.duck_ms.sort_unstable();
        self.answer_ms.sort_unstable();
        let duck = self.duck_ms.get(self.duck_ms.len() / 2).copied();
        let answer = self.answer_ms.get(self.answer_ms.len() / 2).copied();
        let middle = self.stop_ms.get(self.stop_ms.len() / 2).copied();
        let late = self
            .stop_ms
            .get(self.stop_ms.len().saturating_mul(9) / 10)
            .copied();
        let ms = |value: Option<u64>| value.map_or_else(|| "-".to_owned(), |ms| ms.to_string());
        format!(
            "{name:<18} {:>5} {:>6} {:>7} {:>6} {:>8} {:>5} {:>6} {:>8} {:>5} {:>5} {:>8} {:>7} {:>7} {:>7} {:>7} {:>9}",
            self.clips,
            self.ducked,
            self.stopped,
            self.marked,
            self.unmarked,
            self.empty,
            self.over_marked,
            self.over_unmarked,
            self.over_empty,
            self.lost,
            self.misheard,
            self.not_stopped,
            ms(middle),
            ms(late),
            ms(duck),
            ms(answer),
        )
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
    let mut counts: BTreeMap<(&str, &str), Counts> = BTreeMap::new();
    for clip in &clips {
        counts
            .entry((clip.category, clip.half))
            .or_default()
            .take(clip);
    }
    let mut out = std::io::stdout().lock();
    let head = "                   clips ducked stopped marked unmarked empty |over: marked unmarked empty  lost misheard nostop stop_ms     p90 duck_ms answer_ms";
    assert!(writeln!(out, "{head}").is_ok());
    for ((category, half), count) in &mut counts {
        let line = count.line(&format!("{category} {half}"));
        assert!(writeln!(out, "{line}").is_ok());
    }
}
