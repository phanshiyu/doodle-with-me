//! Whose turn it is, and what the agent has already been told. A pure state machine: things go in
//! with the time they happened, and what has to be done comes out. No clock, no files, no threads.
//!
//! `models/turns/Turns.tla` checks the same rules, and the names here follow it. The rules that
//! count sound use `mic_ms`, the microphone sound received so far. The rest use `now_ms`.

use std::collections::VecDeque;

use crate::domain::page::Word;
use crate::domain::talk::Told;

mod words;

pub(crate) use words::{Words, classify, dangling};

/// Quiet after which the person has finished.
const FINISHED_MS: u64 = 600;
/// The same, after words nobody ends a sentence with.
const DANGLING_MS: u64 = 1_600;
/// Steady speech with no words yet after which the agent stops anyway.
const PATIENCE_MS: u64 = 700;
/// No microphone sound for this long, and the turn ends without it.
const STALL_MS: u64 = 1_000;
/// How long the last words may take to arrive, after speech said quiet or the sound stalled.
const SETTLE_MS: u64 = 10_000;
const SETTLE_STALLED_MS: u64 = 500;
/// How long `listen` waits.
const LISTEN_MS: u64 = 90_000;
/// How long a hook may hold words without acknowledging them.
const HOOK_MS: u64 = 2_000;
/// The longest a `say` waits to find out whether the person is saying something.
const SAY_MS: u64 = 3_000;
/// The most sentences and pending calls kept.
const MOST_SENTENCES: usize = 32;
const MOST_SAYS: usize = 16;
/// The most finished remarks kept for an agent that doesn't come back.
const MOST_WAITING: usize = 500;
/// How many hand-overs can be taken back.
const MOST_GIVEN: usize = 4;

/// The two clocks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Clock {
    pub(crate) mic_ms: u64,
    pub(crate) now_ms: u64,
}

/// Something that happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Input {
    /// Only time has passed.
    Tick,
    Talking {
        at_ms: u64,
    },
    Quiet {
        at_ms: u64,
    },
    Heard {
        from_ms: u64,
        until_ms: u64,
        text: String,
        settled: bool,
    },
    Listen {
        call: u64,
    },
    Say {
        call: u64,
        text: String,
    },
    /// The agent gave up on a `listen` or a `say`.
    Cancel {
        call: u64,
    },
    HookAsks {
        hook: u64,
    },
    HookAcks {
        hook: u64,
    },
    HookDies {
        hook: u64,
    },
    /// The page's `progress`, and its answer to `stop`.
    Progress {
        sentence: u64,
        played_ms: u64,
    },
    Played {
        sentence: u64,
    },
    /// The voice's words for a sentence.
    Voice {
        sentence: u64,
        words: Vec<Word>,
    },
    /// The sentence could not be made.
    Failed {
        sentence: u64,
    },
    /// The page went away: nothing unfinished will be played.
    PageLost,
    /// The speech process went away, with whatever it was hearing and making.
    SpeechLost,
}

/// Something to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Output {
    Duck {
        sentence: u64,
    },
    Resume {
        sentence: u64,
    },
    /// Stop this sentence and everything before it.
    Stop {
        sentence: u64,
    },
    Queued {
        call: u64,
        sentence: u64,
    },
    /// The person cut in, so the `say` says nothing.
    CutIn {
        call: u64,
        told: Told,
    },
    /// `told.said` is `None` when nothing has come yet.
    Listened {
        call: u64,
        told: Told,
    },
    /// The answer to a hook. `None` lets the tool run.
    Hooked {
        hook: u64,
        told: Option<Told>,
    },
    /// The words up to here are kept by us now.
    Taken {
        until_ms: u64,
    },
    /// What the person has said so far in this remark.
    Hearing {
        text: String,
    },
    /// A remark is finished.
    Remark {
        text: String,
    },
    /// For the log: the person started or stopped talking this long ago.
    Talked {
        started: bool,
        ago_ms: u64,
    },
    Settled,
    HandedOver,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Floor {
    #[default]
    Free,
    Ducked,
}

/// Speech that is still going on.
#[derive(Debug)]
struct Stretch {
    from_ms: u64,
    words: Words,
    text: String,
}

/// Speech that ended and whose final words are on their way.
#[derive(Debug)]
struct Closing {
    from_ms: u64,
    quiet_ms: u64,
    since_ms: u64,
    words: Words,
    text: String,
    /// The sound stalled, so speech may never have noticed the end.
    stalled: bool,
}

#[derive(Debug)]
struct Segment {
    from_ms: u64,
    text: String,
}

/// What the person is in the middle of saying.
#[derive(Debug, Default)]
struct Remark {
    segments: Vec<Segment>,
    quiet_ms: u64,
    /// They stopped the agent, so there is something to tell even without words.
    cut: bool,
}

impl Remark {
    const fn open(&self) -> bool {
        !self.segments.is_empty() || self.cut
    }

    fn text(&self) -> String {
        let texts: Vec<&str> = self.segments.iter().map(|s| s.text.as_str()).collect();
        texts.join(" ")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ended {
    Played,
    Stopped,
}

#[derive(Debug)]
struct Sentence {
    number: u64,
    text: String,
    words: Vec<Word>,
    played_ms: u64,
    ended: Option<Ended>,
}

impl Sentence {
    /// The part of it that was really played, in words.
    fn heard(&self) -> String {
        if self.ended == Some(Ended::Played) {
            return self.text.clone();
        }
        let words: Vec<&str> = self
            .words
            .iter()
            .filter(|word| word.end_ms <= self.played_ms)
            .map(|word| word.text.as_str())
            .collect();
        words.join(" ")
    }
}

#[derive(Debug)]
struct Hold {
    hook: u64,
    count: usize,
    since_ms: u64,
}

#[derive(Debug)]
struct Listening {
    call: u64,
    until_ms: u64,
}

#[derive(Debug)]
struct Asking {
    call: u64,
    text: String,
    since_ms: u64,
}

#[derive(Debug)]
struct Given {
    call: u64,
    remarks: Vec<String>,
    cut: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Turns {
    mic_ms: u64,
    mic_at_ms: u64,
    stretch: Option<Stretch>,
    closing: VecDeque<Closing>,
    remark: Remark,
    /// Finished remarks not yet handed over.
    waiting: VecDeque<String>,
    given: VecDeque<Given>,
    listening: Option<Listening>,
    says: VecDeque<Asking>,
    hook: Option<Hold>,
    /// The number of the last sentence queued. It only goes up.
    sentence: u64,
    /// Every sentence up to here was stopped.
    dead: u64,
    floor: Floor,
    sentences: VecDeque<Sentence>,
    /// The agent was stopped and hasn't been told.
    cut: bool,
    /// The words up to here are ours.
    taken_ms: u64,
}

impl Turns {
    /// Whether nothing of this sentence may be played or drawn any more.
    pub(crate) const fn is_dead(&self, sentence: u64) -> bool {
        sentence <= self.dead
    }

    /// Forgets a call that ended. Sentence numbers go on from where they were.
    pub(crate) fn new_call(&mut self) {
        *self = Self {
            sentence: self.sentence,
            dead: self.sentence,
            ..Self::default()
        };
    }

    /// Takes in one thing that happened and says what to do about it.
    pub(crate) fn step(&mut self, clock: Clock, input: Input) -> Vec<Output> {
        let mut out = Vec::new();
        if clock.mic_ms > self.mic_ms {
            self.mic_ms = clock.mic_ms;
            self.mic_at_ms = clock.now_ms;
        }
        self.take(clock, input, &mut out);
        self.settle(clock, &mut out);
        out
    }

    fn take(&mut self, clock: Clock, input: Input, out: &mut Vec<Output>) {
        match input {
            Input::Tick => {}
            Input::Talking { at_ms } => self.talking(at_ms, out),
            Input::Quiet { at_ms } => self.quiet(clock, at_ms, false, out),
            Input::Heard {
                from_ms,
                until_ms,
                text,
                settled,
            } => {
                if settled {
                    self.settled(from_ms, until_ms, &text, out);
                } else {
                    self.partial(from_ms, text, out);
                }
            }
            Input::Listen { call } => {
                if let Some(old) = self.listening.replace(Listening {
                    call,
                    until_ms: clock.now_ms.saturating_add(LISTEN_MS),
                }) {
                    out.push(Output::Listened {
                        call: old.call,
                        told: Told {
                            said: None,
                            heard_of_you: String::new(),
                        },
                    });
                }
            }
            Input::Say { call, text } => {
                if self.says.len() < MOST_SAYS {
                    self.says.push_back(Asking {
                        call,
                        text,
                        since_ms: clock.now_ms,
                    });
                } else {
                    out.push(Output::CutIn {
                        call,
                        told: Told {
                            said: None,
                            heard_of_you: String::new(),
                        },
                    });
                }
            }
            Input::Cancel { call } => self.cancel(call),
            Input::HookAsks { hook } => self.hook_asks(clock, hook, out),
            Input::HookAcks { hook } => self.hook_acks(hook, out),
            Input::HookDies { hook } => {
                if self.hook.as_ref().is_some_and(|hold| hold.hook == hook) {
                    self.hook = None;
                }
            }
            Input::Progress {
                sentence,
                played_ms,
            } => {
                if let Some(found) = self.find(sentence) {
                    found.played_ms = found.played_ms.max(played_ms);
                }
            }
            Input::Played { sentence } => {
                // The page plays in order, so the earlier ones ended too.
                for found in &mut self.sentences {
                    if found.number <= sentence && found.ended.is_none() {
                        found.ended = Some(Ended::Played);
                    }
                }
            }
            Input::Voice { sentence, words } => {
                if let Some(found) = self.find(sentence) {
                    found.words = words;
                }
            }
            Input::Failed { sentence } => {
                if let Some(found) = self.find(sentence) {
                    found.words.clear();
                    found.ended = Some(Ended::Stopped);
                }
            }
            Input::PageLost => self.lose(out),
            Input::SpeechLost => {
                self.lose(out);
                let now = self.mic_ms;
                if self.stretch.is_some() {
                    self.quiet(clock, now, true, out);
                }
                while let Some(closing) = self.closing.pop_front() {
                    let text = closing.text.clone();
                    self.resolve(&closing, closing.from_ms, &text, out);
                }
            }
        }
    }

    fn find(&mut self, number: u64) -> Option<&mut Sentence> {
        self.sentences
            .iter_mut()
            .find(|sentence| sentence.number == number)
    }

    /// Whether a sentence is queued or sounding.
    fn live(&self) -> bool {
        self.sentences
            .iter()
            .any(|sentence| sentence.ended.is_none())
    }

    fn stop(&mut self, out: &mut Vec<Output>) {
        self.dead = self.sentence;
        for sentence in &mut self.sentences {
            sentence.ended.get_or_insert(Ended::Stopped);
        }
        self.floor = Floor::Free;
        self.cut = true;
        out.push(Output::Stop {
            sentence: self.sentence,
        });
    }

    /// The person stopped the agent.
    fn interrupt(&mut self, out: &mut Vec<Output>) {
        self.stop(out);
        self.remark.cut = true;
    }

    /// Whatever was unfinished is gone.
    fn lose(&mut self, out: &mut Vec<Output>) {
        if self.live() || self.floor == Floor::Ducked {
            self.stop(out);
        }
    }

    fn talking(&mut self, at_ms: u64, out: &mut Vec<Output>) {
        if self.stretch.is_some() {
            return;
        }
        self.stretch = Some(Stretch {
            from_ms: at_ms,
            words: Words::None,
            text: String::new(),
        });
        out.push(Output::Talked {
            started: true,
            ago_ms: self.mic_ms.saturating_sub(at_ms),
        });
        if self.live() && self.floor == Floor::Free {
            self.floor = Floor::Ducked;
            out.push(Output::Duck {
                sentence: self.sentence,
            });
        }
    }

    fn quiet(&mut self, clock: Clock, at_ms: u64, stalled: bool, out: &mut Vec<Output>) {
        let Some(stretch) = self.stretch.take() else {
            return;
        };
        self.remark.quiet_ms = at_ms;
        out.push(Output::Talked {
            started: false,
            ago_ms: self.mic_ms.saturating_sub(at_ms),
        });
        self.closing.push_back(Closing {
            from_ms: stretch.from_ms,
            quiet_ms: at_ms,
            since_ms: clock.now_ms,
            words: stretch.words,
            text: stretch.text,
            stalled,
        });
    }

    fn partial(&mut self, from_ms: u64, text: String, out: &mut Vec<Output>) {
        // One that begins before the words we took would repeat them. The next one won't.
        if from_ms < self.taken_ms {
            return;
        }
        let Some(stretch) = &mut self.stretch else {
            return;
        };
        let words = classify(&text);
        stretch.words = stretch.words.max(words);
        if words != Words::None {
            stretch.text = text;
            let so_far = [self.remark.text(), stretch.text.clone()].join(" ");
            out.push(Output::Hearing {
                text: so_far.trim().to_owned(),
            });
        }
        if words == Words::Real && self.floor == Floor::Ducked {
            self.interrupt(out);
        }
    }

    fn settled(&mut self, from_ms: u64, until_ms: u64, text: &str, out: &mut Vec<Output>) {
        // One reading answers every stretch that ended up to where it was read.
        let mut answered: Option<Closing> = None;
        while self
            .closing
            .front()
            .is_some_and(|closing| closing.quiet_ms <= until_ms)
        {
            let Some(mut next) = self.closing.pop_front() else {
                break;
            };
            if let Some(earlier) = &answered {
                next.from_ms = earlier.from_ms;
                next.words = next.words.max(earlier.words);
            }
            answered = Some(next);
        }
        if let Some(closing) = answered {
            out.push(Output::Settled);
            self.resolve(&closing, from_ms, text, out);
        }
    }

    /// A stretch of speech is over and these are its words.
    fn resolve(&mut self, closing: &Closing, from_ms: u64, text: &str, out: &mut Vec<Output>) {
        let words = classify(text);
        self.taken_ms = self.taken_ms.max(closing.quiet_ms);
        out.push(Output::Taken {
            until_ms: closing.quiet_ms,
        });
        let mut keep = words != Words::None;
        if self.floor == Floor::Ducked {
            if words == Words::Real || closing.words == Words::Real {
                self.interrupt(out);
            } else {
                // A nod over the agent is dropped and it carries on. If it had already finished,
                // "yeah" is an answer.
                keep = keep && !self.live();
                if self.stretch.is_none() && self.closing.is_empty() {
                    self.floor = Floor::Free;
                    out.push(Output::Resume {
                        sentence: self.sentence,
                    });
                }
            }
        }
        if keep {
            // A later reading that reaches back covers the earlier ones.
            self.remark.segments.retain(|s| s.from_ms < from_ms);
            self.remark.segments.push(Segment {
                from_ms,
                text: text.trim().to_owned(),
            });
            out.push(Output::Hearing {
                text: self.remark.text(),
            });
        }
    }

    fn cancel(&mut self, call: u64) {
        if self.listening.as_ref().is_some_and(|l| l.call == call) {
            self.listening = None;
        }
        self.says.retain(|say| say.call != call);
        // The answer may have crossed the cancel on its way out. The words come back.
        let Some(at) = self.given.iter().position(|given| given.call == call) else {
            return;
        };
        if let Some(given) = self.given.remove(at) {
            // Behind whatever a hook is showing: its acknowledgement takes from the front.
            let at = self.hook.as_ref().map_or(0, |hold| hold.count);
            for remark in given.remarks.into_iter().rev() {
                self.waiting.insert(at.min(self.waiting.len()), remark);
            }
            self.cut = self.cut || given.cut;
        }
    }

    /// What the agent hasn't heard about its own sentences. Those that ended are not told again.
    fn heard_of_you(&mut self) -> String {
        let parts: Vec<String> = self
            .sentences
            .iter()
            .map(Sentence::heard)
            .filter(|part| !part.is_empty())
            .collect();
        self.sentences.retain(|sentence| sentence.ended.is_none());
        parts.join(" ")
    }

    fn joined<'a>(remarks: impl Iterator<Item = &'a String>) -> String {
        let remarks: Vec<&str> = remarks
            .map(String::as_str)
            .filter(|text| !text.is_empty())
            .collect();
        remarks.join(" ")
    }

    /// Hands every waiting remark to a `listen` or a `say`.
    fn hand_over(&mut self, call: u64, out: &mut Vec<Output>) -> Option<String> {
        let cut = std::mem::take(&mut self.cut);
        if self.waiting.is_empty() {
            return None;
        }
        let remarks: Vec<String> = self.waiting.drain(..).collect();
        let said = Self::joined(remarks.iter());
        if self.given.len() >= MOST_GIVEN {
            self.given.pop_front();
        }
        self.given.push_back(Given { call, remarks, cut });
        out.push(Output::HandedOver);
        Some(said)
    }

    fn hook_asks(&mut self, clock: Clock, hook: u64, out: &mut Vec<Output>) {
        let said = Self::joined(self.waiting.iter());
        if self.listening.is_some() || self.hook.is_some() || said.is_empty() {
            out.push(Output::Hooked { hook, told: None });
            return;
        }
        self.hook = Some(Hold {
            hook,
            count: self.waiting.len(),
            since_ms: clock.now_ms,
        });
        let parts: Vec<String> = self
            .sentences
            .iter()
            .map(Sentence::heard)
            .filter(|part| !part.is_empty())
            .collect();
        out.push(Output::Hooked {
            hook,
            told: Some(Told {
                said: Some(said),
                heard_of_you: parts.join(" "),
            }),
        });
    }

    fn hook_acks(&mut self, hook: u64, out: &mut Vec<Output>) {
        let Some(hold) = self.hook.take_if(|hold| hold.hook == hook) else {
            return;
        };
        self.waiting.drain(..hold.count.min(self.waiting.len()));
        self.cut = false;
        self.sentences.retain(|sentence| sentence.ended.is_none());
        out.push(Output::HandedOver);
    }

    fn settle(&mut self, clock: Clock, out: &mut Vec<Output>) {
        let stalled = clock.now_ms.saturating_sub(self.mic_at_ms) >= STALL_MS;
        if stalled && self.stretch.is_some() {
            self.quiet(clock, self.mic_ms, true, out);
        }
        if self.floor == Floor::Ducked
            && self.stretch.as_ref().is_some_and(|stretch| {
                stretch.words == Words::None
                    && self.mic_ms.saturating_sub(stretch.from_ms) >= PATIENCE_MS
            })
        {
            self.interrupt(out);
        }
        while self.closing.front().is_some_and(|closing| {
            let patience = if closing.stalled {
                SETTLE_STALLED_MS
            } else {
                SETTLE_MS
            };
            clock.now_ms.saturating_sub(closing.since_ms) >= patience
        }) {
            let Some(closing) = self.closing.pop_front() else {
                break;
            };
            let text = closing.text.clone();
            self.resolve(&closing, closing.from_ms, &text, out);
        }
        self.finish(stalled, out);
        if self
            .hook
            .as_ref()
            .is_some_and(|hold| clock.now_ms.saturating_sub(hold.since_ms) >= HOOK_MS)
        {
            self.hook = None;
        }
        self.answer_says(clock, out);
        self.answer_listen(clock, out);
    }

    /// The remark is finished once it has been quiet long enough.
    fn finish(&mut self, stalled: bool, out: &mut Vec<Output>) {
        if self.stretch.is_some() || !self.closing.is_empty() || !self.remark.open() {
            return;
        }
        let text = self.remark.text();
        let wait = if dangling(&text) {
            DANGLING_MS
        } else {
            FINISHED_MS
        };
        if !stalled && self.mic_ms.saturating_sub(self.remark.quiet_ms) < wait {
            return;
        }
        self.remark = Remark::default();
        if self.waiting.len() >= MOST_WAITING {
            self.waiting.pop_front();
            if let Some(hold) = &mut self.hook {
                hold.count = hold.count.saturating_sub(1);
            }
        }
        out.push(Output::Remark { text: text.clone() });
        self.waiting.push_back(text);
    }

    /// Somebody is talking, or their remark isn't finished.
    fn busy(&self) -> bool {
        self.stretch.is_some() || !self.closing.is_empty() || self.remark.open()
    }

    /// Queues each waiting `say`, or tells it the person cut in. One that can't be decided yet
    /// stays, and so do the ones behind it.
    fn answer_says(&mut self, clock: Clock, out: &mut Vec<Output>) {
        while let Some(say) = self.says.front() {
            if self.hook.is_some() {
                return;
            }
            let speaking = self.stretch.is_some() || !self.closing.is_empty();
            let long = clock.now_ms.saturating_sub(say.since_ms) >= SAY_MS;
            let call = say.call;
            let cut_in = if !self.waiting.is_empty() || self.cut {
                if !speaking && self.remark.open() && !long {
                    return;
                }
                true
            } else if self.busy() {
                let real = self
                    .stretch
                    .as_ref()
                    .is_some_and(|s| s.words == Words::Real)
                    || self.closing.iter().any(|c| c.words == Words::Real);
                let nodding = self.floor == Floor::Ducked && !self.remark.open() && !real;
                if !nodding && !real && !long {
                    return;
                }
                !nodding
            } else {
                false
            };
            let Some(say) = self.says.pop_front() else {
                return;
            };
            if cut_in {
                let said = self.hand_over(call, out);
                let said = said.filter(|said| !said.is_empty());
                let heard_of_you = self.heard_of_you();
                out.push(Output::CutIn {
                    call,
                    told: Told { said, heard_of_you },
                });
            } else {
                self.sentence = self.sentence.saturating_add(1);
                if self.sentences.len() >= MOST_SENTENCES {
                    self.sentences.pop_front();
                }
                self.sentences.push_back(Sentence {
                    number: self.sentence,
                    text: say.text,
                    words: Vec::new(),
                    played_ms: 0,
                    ended: None,
                });
                out.push(Output::Queued {
                    call,
                    sentence: self.sentence,
                });
            }
        }
    }

    fn answer_listen(&mut self, clock: Clock, out: &mut Vec<Output>) {
        let Some(listening) = &self.listening else {
            return;
        };
        let call = listening.call;
        let ready = !self.busy() && self.hook.is_none() && !self.waiting.is_empty();
        if !ready && clock.now_ms < listening.until_ms {
            return;
        }
        self.listening = None;
        let said = if ready {
            self.hand_over(call, out)
        } else {
            None
        };
        let heard_of_you = self.heard_of_you();
        out.push(Output::Listened {
            call,
            told: Told { said, heard_of_you },
        });
    }
}

#[cfg(test)]
mod random;
#[cfg(test)]
mod tests;
