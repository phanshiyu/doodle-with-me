//! Random calls, checked against what `models/turns/Turns.tla` promises. The person, speech and the
//! page are played by a small world that delays messages the way they can be delayed.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::*;
use crate::domain::talk::Told;

const STEP: u64 = 20;

/// xorshift64*, so a failing run can be run again from its seed.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0
            .wrapping_mul(0x2545_F491_4F6C_DD1D)
            .checked_rem(sides)
            .unwrap_or(0)
    }

    fn one_in(&mut self, sides: u64) -> bool {
        self.roll(sides) == 0
    }
}

/// What the person is saying: nothing, a nod, or words that name the remark.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Cough,
    Nod,
    Words,
    /// Words speech is not sure of.
    Doubt,
}

/// A stretch of talking whose sound speech still keeps.
struct Kept {
    from: u64,
    until: u64,
    text: String,
    sure: bool,
}

struct Person {
    from: u64,
    kind: Kind,
    token: u64,
}

#[derive(Default)]
struct World {
    clock: Clock,
    turns: Turns,
    person: Option<Person>,
    /// The sound speech keeps: it reads all of it again at each pause.
    sound: Vec<Kept>,
    /// Messages from speech, in order.
    speech: VecDeque<Input>,
    /// Messages to the page, in order.
    to_page: VecDeque<Output>,
    from_page: VecDeque<Input>,
    /// The page: sentences in line, the one sounding, how far, ducked, and what it has stopped.
    line: VecDeque<u64>,
    playing: Option<(u64, u64)>,
    soft: bool,
    page_dead: u64,
    /// Words that must reach the agent, and how often each did.
    owed: BTreeSet<u64>,
    told: BTreeMap<u64, u32>,
    /// Where each nod ended, to tell a reading of one from a reading that only holds an older one.
    nod_ends: BTreeSet<u64>,
    /// Nods that were answers, and how many of them reached the agent.
    owed_nods: usize,
    told_nods: usize,
    /// The last call that was handed words, which a late cancel takes back.
    last_given: Option<(u64, Vec<u64>, usize)>,
    calls: u64,
    listening: Option<u64>,
    hook: Option<(u64, Vec<u64>, usize)>,
    tokens: u64,
    duck_open: bool,
    /// Whether the current stretch may stop the agent.
    may_stop: bool,
    seed: u64,
    /// Which calls came with a drawing.
    draws: BTreeMap<u64, bool>,
    /// When each `say` arrived, and when words last went out with one.
    arrived: BTreeMap<u64, u64>,
    handed: Option<u64>,
    /// The sentence each drawing began as, by its number now.
    root: BTreeMap<u64, u64>,
    /// What became of each drawing: `drawn` with its voice, `kept`, `dropped`.
    outcome: BTreeMap<u64, BTreeSet<&'static str>>,
    /// The page's lane for kept drawings, which a stop doesn't touch.
    kept_line: VecDeque<u64>,
    /// What came out and went in, for the message of a failure.
    story: Vec<String>,
}

fn said_again(tokens: &[u64], nods: usize) -> String {
    let mut words: Vec<String> = tokens.iter().map(|token| format!("w{token}")).collect();
    words.extend(std::iter::repeat_n("yeah".to_owned(), nods));
    words.join(" ")
}

fn tokens_in(text: &str) -> Vec<u64> {
    text.split_whitespace()
        .filter_map(|word| word.strip_prefix('w'))
        .filter_map(|n| n.parse().ok())
        .collect()
}

impl World {
    fn give(&mut self, input: Input) {
        let lost = matches!(input, Input::PageLost | Input::SpeechLost);
        if !matches!(
            input,
            Input::Tick | Input::Progress { .. } | Input::Heard { .. }
        ) {
            self.story.push(format!("in {input:?}"));
        }
        let out = self.turns.step(self.clock, input);
        for output in out {
            if !matches!(
                output,
                Output::Hearing { .. }
                    | Output::Talked { .. }
                    | Output::Taken { .. }
                    | Output::Settled
            ) {
                self.story.push(format!("out {output:?}"));
            }
            self.check(&output, lost);
        }
        // `NeverBothWait` in the model.
        // `NoInkAfterObjection`: an objection leaves nothing kept, and a stop takes no kept
        // drawing.
        assert!(
            !self.turns.objected() || self.turns.kept.is_empty(),
            "seed {}: kept drawings stand after an objection",
            self.seed
        );
        assert!(
            self.turns.kept.iter().all(|k| !self.turns.is_dead(*k)),
            "seed {}: a kept drawing was stopped",
            self.seed
        );
        let waits = self.turns.listening.as_ref().is_some_and(|l| !l.for_look);
        let owed = self
            .turns
            .owed
            .as_ref()
            .is_some_and(|o| o.told_by.is_none());
        assert!(!(waits && owed), "seed {}: both wait", self.seed);
    }

    fn record(&mut self, call: u64, text: Option<&String>) {
        let Some(text) = text else { return };
        let tokens = tokens_in(text);
        let nods = text.split_whitespace().filter(|w| *w == "yeah").count();
        self.told_nods = self.told_nods.saturating_add(nods);
        for token in &tokens {
            let count = self.told.entry(*token).or_default();
            *count = count.saturating_add(1);
            assert_eq!(*count, 1, "seed {}: told twice: w{token}", self.seed);
        }
        self.last_given = Some((call, tokens, nods));
    }

    /// A sentence was queued: it is no one's turn but the agent's, and nothing it was told
    /// of is left unanswered.
    fn queued(&mut self, output: &Output, call: u64, sentence: u64) {
        let seed = self.seed;
        assert!(!self.turns.is_dead(sentence), "seed {seed}");
        if self.draws.get(&call).copied().unwrap_or(false) {
            self.root.insert(sentence, sentence);
        }
        let real = self.turns.stretch.as_ref().map(|s| s.reading.words);
        assert!(
            !self.turns.talking_now()
                || (self.turns.floor == Floor::Ducked && real != Some(Words::Real)),
            "seed {seed}: queued over the person"
        );
        // `NoSayPastSureWords` in the model: only unsure words may wait while a sentence is queued.
        assert!(
            self.turns.waiting.iter().all(|w| w.doubtful),
            "seed {seed}: unheard words"
        );
        // `EarlySayAnswersNothing` in the model: written before the words could be read.
        let at = self.arrived.get(&call).copied();
        assert!(
            self.handed
                .is_none_or(|h| at.is_none_or(|at| at >= h.saturating_add(800))),
            "seed {seed}: a say written before the words could be read was queued"
        );
        self.to_page.push_back(output.clone());
    }

    fn check(&mut self, output: &Output, lost: bool) {
        let seed = self.seed;
        match output {
            Output::Taken { until_ms } => {
                // As speech does: a pause already read with that sound in it is read again.
                let read_with_it = self.sound.iter().any(|kept| kept.until <= *until_ms)
                    && self.sound.iter().any(|kept| kept.until > *until_ms);
                self.sound.retain(|kept| kept.until > *until_ms);
                if read_with_it {
                    self.read_kept();
                }
            }
            Output::Duck { .. } => {
                self.duck_open = true;
                self.to_page.push_back(output.clone());
            }
            Output::Resume { .. } => {
                self.duck_open = false;
                self.to_page.push_back(output.clone());
            }
            Output::Stop { .. } => {
                self.duck_open = false;
                // A stop needs real words, never a nod or sound alone.
                assert!(
                    lost || self.may_stop,
                    "seed {seed}: something other than words stopped the agent"
                );
                self.to_page.push_back(output.clone());
            }
            // Said again: to the page it is a sentence like any other.
            Output::Again { old, sentence, .. } => {
                assert!(!self.turns.is_dead(*sentence), "seed {seed}");
                if let Some(root) = self.root.get(old).copied() {
                    self.root.insert(*sentence, root);
                }
                self.to_page.push_back(Output::Queued {
                    call: 0,
                    sentence: *sentence,
                });
            }
            Output::Queued { call, sentence } => self.queued(output, *call, *sentence),
            Output::CutIn {
                call,
                told,
                drawing,
            } => {
                assert_eq!(
                    drawing.is_some(),
                    self.draws.get(call).copied().unwrap_or(false),
                    "seed {seed}: a cut-in say's drawing is held"
                );
                if let Some(drawing) = drawing {
                    self.root.insert(*drawing, *drawing);
                }
                self.record(*call, told.said.as_ref());
                if told.said.is_some() {
                    self.handed = Some(self.clock.now_ms);
                }
            }
            Output::Listened { call, told } => {
                if self.listening == Some(*call) {
                    self.listening = None;
                }
                self.record(*call, told.said.as_ref());
            }
            Output::Kept { .. } | Output::Dropped { .. } | Output::Scrap { .. } => {
                self.drawings(output);
            }
            // Never over words that are waiting for the agent.
            Output::SayFirst { .. } => {
                assert!(
                    self.turns.waiting.is_empty(),
                    "seed {seed}: held over words"
                );
            }
            Output::Hooked {
                hook,
                told: Some(Told {
                    said: Some(said), ..
                }),
            } => {
                let nods = said.split_whitespace().filter(|w| *w == "yeah").count();
                self.hook = Some((*hook, tokens_in(said), nods));
            }
            _ => {}
        }
    }

    /// What became of a drawing: kept, taken back, or scrapped by an objection.
    fn drawings(&mut self, output: &Output) {
        let seed = self.seed;
        match output {
            Output::Kept { old, sentence } => {
                // `NoInkAfterObjection`: nothing is kept once somebody has objected.
                assert!(
                    !self.turns.objected(),
                    "seed {seed}: kept after an objection"
                );
                if let Some(root) = self.root.get(old).copied() {
                    self.root.insert(*sentence, root);
                    self.outcome.entry(root).or_default().insert("kept");
                }
                self.kept_line.push_back(*sentence);
            }
            Output::Dropped { sentence } => {
                if let Some(root) = self.root.get(sentence).copied() {
                    self.outcome.entry(root).or_default().insert("dropped");
                }
            }
            Output::Scrap { sentences } => {
                for sentence in sentences {
                    if let Some(root) = self.root.get(sentence).copied() {
                        self.outcome.entry(root).or_default().insert("dropped");
                    }
                }
                self.kept_line.retain(|n| !sentences.contains(n));
            }
            _ => {}
        }
    }

    /// Speech reads everything it keeps, the talking that just ended included.
    fn pause(&mut self, stretch: Kept) {
        let at_ms = stretch.until;
        self.sound.push(stretch);
        self.speech.push_back(Input::Quiet { at_ms });
        self.read_kept();
    }

    /// The final reading of everything kept, up to the last pause.
    fn read_kept(&mut self) {
        let Some(at_ms) = self.sound.last().map(|kept| kept.until) else {
            return;
        };
        let from_ms = self.sound.first().map_or(at_ms, |kept| kept.from);
        let texts: Vec<&str> = self
            .sound
            .iter()
            .map(|kept| kept.text.as_str())
            .filter(|text| !text.is_empty())
            .collect();
        let sure = self.sound.iter().all(|kept| kept.sure);
        self.speech.push_back(Input::Heard {
            from_ms,
            until_ms: at_ms,
            text: texts.join(" "),
            sure,
            settled: true,
        });
    }

    fn person_acts(&mut self, dice: &mut Dice) {
        let Some(person) = &self.person else {
            if dice.one_in(25) {
                self.tokens = self.tokens.saturating_add(1);
                let kind = match dice.roll(7) {
                    0 => Kind::Cough,
                    1 => Kind::Nod,
                    2 => Kind::Doubt,
                    _ => Kind::Words,
                };
                let from = self.clock.mic_ms;
                self.person = Some(Person {
                    from,
                    kind,
                    token: self.tokens,
                });
                self.may_stop = false;
                self.speech.push_back(Input::Talking { at_ms: from });
            }
            return;
        };
        let (from, kind, token) = (person.from, person.kind, person.token);
        let text = match kind {
            Kind::Cough => String::new(),
            Kind::Nod => "yeah".to_owned(),
            // Some of what is said objects, which the agent gets all the same.
            Kind::Words if token % 5 == 0 => format!("no w{token}"),
            Kind::Words | Kind::Doubt => format!("w{token}"),
        };
        let sure = kind != Kind::Doubt;
        if dice.one_in(40) && self.turns.taken_ms > 0 {
            // A reading that reaches back over words already taken.
            self.speech.push_back(Input::Heard {
                from_ms: 0,
                until_ms: self.clock.mic_ms,
                text: "w0".to_owned(),
                sure: true,
                settled: false,
            });
        }
        if dice.one_in(20) {
            let until = self.clock.mic_ms;
            if kind == Kind::Nod {
                self.nod_ends.insert(until);
            }
            self.pause(Kept {
                from,
                until,
                text,
                sure,
            });
            if kind == Kind::Words {
                self.owed.insert(token);
            }
            self.person = None;
        } else if dice.one_in(8) {
            self.speech.push_back(Input::Heard {
                from_ms: from,
                until_ms: self.clock.mic_ms,
                text,
                sure,
                settled: false,
            });
        }
    }

    /// Hands over what speech said.
    fn deliver(&mut self, input: Input) {
        if let Input::Heard {
            from_ms,
            until_ms,
            text,
            settled,
            ..
        } = &input
        {
            let stale =
                !settled && (*from_ms < self.turns.taken_ms || *from_ms < self.turns.resolved_ms);
            self.may_stop = self.may_stop || (!stale && classify(text) == Words::Real);
            // A "yeah" after the agent has finished is an answer.
            // A stale reading is ignored; the one that follows it is the one that counts.
            if *settled
                && *from_ms >= self.turns.taken_ms
                && self.nod_ends.contains(until_ms)
                && !self.turns.live()
                && !self.turns.closing.is_empty()
            {
                self.owed_nods = self.owed_nods.saturating_add(1);
            }
        }
        self.give(input);
    }

    fn page_acts(&mut self, dice: &mut Dice) {
        let next = if dice.one_in(2) {
            self.to_page.pop_front()
        } else {
            None
        };
        match next {
            Some(Output::Queued { sentence, .. }) if sentence > self.page_dead => {
                self.line.push_back(sentence);
            }
            Some(Output::Stop { sentence }) => {
                self.page_dead = sentence;
                self.soft = false;
                self.line.retain(|n| *n > sentence);
                if let Some((n, played_ms)) = self.playing
                    && n <= sentence
                {
                    self.playing = None;
                    self.from_page.push_back(Input::Progress {
                        sentence: n,
                        played_ms,
                    });
                }
            }
            Some(Output::Duck { .. }) => self.soft = true,
            Some(Output::Resume { .. }) => self.soft = false,
            _ => {}
        }
        // The kept drawings are finished one after the other, whatever is said or stopped. Each
        // waits its turn on the page, behind the sentences before it that are still to be played.
        let behind = |n: u64| {
            self.playing.is_some_and(|(playing, _)| playing < n)
                || self.line.iter().any(|queued| *queued < n)
                || self
                    .to_page
                    .iter()
                    .any(|out| matches!(out, Output::Queued { sentence, .. } if *sentence < n))
        };
        if dice.one_in(15)
            && self.kept_line.front().is_some_and(|n| !behind(*n))
            && let Some(sentence) = self.kept_line.pop_front()
        {
            if let Some(root) = self.root.get(&sentence).copied() {
                self.outcome.entry(root).or_default().insert("drawn");
            }
            self.from_page.push_back(Input::Played { sentence });
        }
        match &mut self.playing {
            None => {
                if let Some(next) = self.line.pop_front() {
                    assert!(next > self.page_dead, "seed {}: stopped sound", self.seed);
                    self.playing = Some((next, 0));
                }
            }
            Some((n, played)) => {
                *played = played.saturating_add(STEP);
                if dice.one_in(30) {
                    if let Some(root) = self.root.get(n).copied() {
                        self.outcome.entry(root).or_default().insert("drawn");
                    }
                    self.from_page.push_back(Input::Played { sentence: *n });
                    self.playing = None;
                }
            }
        }
        if dice.one_in(3)
            && let Some(input) = self.from_page.pop_front()
        {
            self.give(input);
        }
    }

    fn agent_acts(&mut self, dice: &mut Dice) {
        // Calls overlap, so the agent does other things while a hook holds words.
        if let Some((hook, shown, nods)) = self.hook.clone()
            && dice.one_in(12)
        {
            self.hook = None;
            // The hold may have timed out, and then the acknowledgement counts for nothing.
            let held = self.turns.hook.as_ref().is_some_and(|h| h.hook == hook);
            if dice.one_in(4) {
                self.give(Input::HookDies { hook });
            } else if held {
                self.record(hook, Some(&said_again(&shown, nods)));
                self.give(Input::HookAcks { hook });
            }
            return;
        }
        if !dice.one_in(30) {
            return;
        }
        self.calls = self.calls.saturating_add(1);
        let call = self.calls;
        match dice.roll(9) {
            0..=2 => {
                if self.listening.is_none() {
                    self.listening = Some(call);
                    self.give(Input::Listen {
                        call,
                        for_look: false,
                    });
                }
            }
            3..=5 => {
                // Not rolled, so that the other rolls fall as they always did.
                let draws = call.is_multiple_of(2);
                self.draws.insert(call, draws);
                self.arrived.insert(call, self.clock.now_ms);
                self.give(Input::Say {
                    call,
                    text: "one two".to_owned(),
                    draws: if draws { Draws::Agent } else { Draws::Nothing },
                });
            }
            6 => self.give(Input::HookAsks { hook: call }),
            7 => self.cancel_late(),
            _ => {
                if let Some(call) = self.listening.take() {
                    self.give(Input::Cancel { call });
                }
            }
        }
    }

    fn pass(&mut self) {
        self.clock.now_ms = self.clock.now_ms.saturating_add(STEP);
        self.clock.mic_ms = self.clock.mic_ms.saturating_add(STEP);
    }

    /// A cancel that crossed its answer: the words are to be told again.
    fn cancel_late(&mut self) {
        let Some((call, tokens, nods)) = self.last_given.take() else {
            return;
        };
        if !self.turns.given.iter().any(|given| given.call == call) {
            return;
        }
        for token in &tokens {
            self.told.remove(token);
        }
        self.told_nods = self.told_nods.saturating_sub(nods);
        self.give(Input::Cancel { call });
    }

    fn tick(&mut self, dice: &mut Dice) {
        self.pass();
        self.person_acts(dice);
        if dice.one_in(2)
            && let Some(input) = self.speech.pop_front()
        {
            self.deliver(input);
        }
        self.page_acts(dice);
        self.agent_acts(dice);
        if dice.one_in(4_000) {
            // Speech dies: what it hadn't delivered is gone.
            self.speech.clear();
            self.sound.clear();
            self.person = None;
            let kept = self
                .turns
                .stretch
                .as_ref()
                .map(|s| tokens_in(&s.reading.text));
            let closing: Vec<u64> = self
                .turns
                .closing
                .iter()
                .flat_map(|c| tokens_in(&c.reading.text))
                .collect();
            let known: BTreeSet<u64> = kept
                .into_iter()
                .flatten()
                .chain(closing)
                .chain(
                    self.turns
                        .remark
                        .segments
                        .iter()
                        .flat_map(|s| tokens_in(&s.text)),
                )
                .chain(self.turns.waiting.iter().flat_map(|t| tokens_in(&t.text)))
                .collect();
            self.owed_nods = self.told_nods;
            let told = &self.told;
            self.owed
                .retain(|token| known.contains(token) || told.contains_key(token));
            self.give(Input::SpeechLost);
        }
        self.give(Input::Tick);
    }

    /// Everybody stops doing new things, and the agent keeps listening until all is quiet.
    fn drain(&mut self, dice: &mut Dice) {
        if let Some(person) = self.person.take() {
            let at_ms = self.clock.mic_ms;
            let text = if person.kind == Kind::Words {
                self.owed.insert(person.token);
                self.may_stop = true;
                format!("w{}", person.token)
            } else {
                String::new()
            };
            // Unsure words are owed nothing, and may or may not arrive.
            self.pause(Kept {
                from: person.from,
                until: at_ms,
                text,
                sure: person.kind != Kind::Doubt,
            });
        }
        for round in 0..3_000 {
            self.pass();
            if let Some(input) = self.speech.pop_front() {
                self.deliver(input);
            }
            self.page_acts(dice);
            if let Some((hook, shown, nods)) = self.hook.take()
                && self.turns.hook.as_ref().is_some_and(|h| h.hook == hook)
            {
                self.record(hook, Some(&said_again(&shown, nods)));
                self.give(Input::HookAcks { hook });
            }
            if self.listening.is_none() && round % 50 == 0 {
                self.calls = self.calls.saturating_add(1);
                self.listening = Some(self.calls);
                self.give(Input::Listen {
                    call: self.calls,
                    for_look: false,
                });
            }
            self.give(Input::Tick);
        }
    }
}

#[test]
fn random_calls_keep_the_promises_of_the_model() {
    for seed in 1..=400_u64 {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut world = World {
            seed,
            ..World::default()
        };
        for _ in 0..3_000 {
            world.tick(&mut dice);
        }
        world.drain(&mut dice);
        for token in &world.owed {
            assert_eq!(
                world.told.get(token),
                Some(&1),
                "seed {seed}: w{token} never arrived"
            );
        }
        assert!(!world.duck_open && !world.soft, "seed {seed}: still ducked");
        // `EveryDrawingEnds` and `InkOnce`: each drawing asked for was drawn or dropped, never
        // both kept and dropped, and no kept one is left.
        assert!(
            world.turns.kept.is_empty(),
            "seed {seed}: a kept drawing never ended"
        );
        for root in world.root.values() {
            let outcomes = world.outcome.get(root);
            let told: Vec<&String> = world
                .story
                .iter()
                .filter(|line| {
                    [
                        format!("sentence: {root}"),
                        format!("old: {root}"),
                        format!("[{root}"),
                    ]
                    .iter()
                    .any(|key| line.contains(key.as_str()))
                        || [
                            "Stop {", "Played", "Kept", "Scrap", "Again", "Dropped", "CutIn",
                        ]
                        .iter()
                        .any(|key| line.contains(key))
                })
                .collect();
            assert!(
                outcomes.is_some_and(|o| !o.is_empty()),
                "seed {seed}: drawing {root} was lost: {told:#?} line {:?} playing {:?} page_dead {} to_page {}",
                world.line,
                world.playing,
                world.page_dead,
                world.to_page.len()
            );
        }
        assert!(
            world.told_nods >= world.owed_nods,
            "seed {seed}: an answer was lost: {} of {}",
            world.told_nods,
            world.owed_nods
        );
        assert!(
            world.turns.sentences.iter().all(|s| s.ended.is_some())
                || world.playing.is_some()
                || !world.line.is_empty(),
            "seed {seed}: a sentence never ends"
        );
    }
}
