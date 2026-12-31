//! Whose turn it is, and what the agent has already been told. A pure state machine: things go in
//! with the time they happened, and what has to be done comes out. No clock, no files, no threads.
//!
//! `models/turns/Turns.tla` checks the same rules, and the names here follow it. The rules that
//! count sound use `mic_ms`, the microphone sound received so far. The rest use `now_ms`.

use std::collections::VecDeque;

use crate::domain::page::Word;
use crate::domain::talk::{MOST_SAYS, Told};

mod doubt;
mod keeping;
mod objection;
mod unread;
mod withdraw;
mod words;

use objection::objects;
pub(crate) use words::{Words, classify, dangling, ends_sentence, first_real, says_yes, scrap};

/// Quiet after which the person has finished.
const FINISHED_MS: u64 = 600;
/// The same, after a finished sentence that speech is sure of.
const FINISHED_SURE_MS: u64 = 400;
/// The same, after words nobody ends a sentence with.
const DANGLING_MS: u64 = 1_600;
/// Sound with no words for this long is noise, however long it goes on.
const NOISE_MS: u64 = 1_500;
/// While noise goes on, speech is told to forget all but this much of it, so that readings stay
/// quick and words that follow are not held up.
const NOISE_KEPT_MS: u64 = 1_500;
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
/// The most finished remarks kept for an agent that doesn't come back.
const MOST_WAITING: usize = 500;
/// How many hand-overs can be taken back.
const MOST_GIVEN: usize = 4;
/// How many words of a sentence that was never heard are enough to tell which it was.
const MOST_NAMED_WORDS: usize = 8;

/// The two clocks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Clock {
    pub(crate) mic_ms: u64,
    pub(crate) now_ms: u64,
}

/// What a `say` has to draw.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Draws {
    #[default]
    Nothing,
    /// The agent asked for a drawing.
    Agent,
    /// The app's own stroke: it is not the agent asking again.
    Own,
}

/// Something that happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Input {
    /// Only time has passed.
    Tick,
    /// Speech heard real speech just now and could not make out a word of it.
    Unclear,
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
        /// Speech was confident of the words.
        sure: bool,
        settled: bool,
    },
    Listen {
        call: u64,
        /// A `look` waiting to hear what cut in. What it gets goes out with the look, not with a
        /// `listen` the agent made.
        for_look: bool,
    },
    Say {
        call: u64,
        text: String,
        draws: Draws,
    },
    /// The agent gave up on a `listen` or a `say`.
    Cancel {
        call: u64,
    },
    /// The agent's `listen` ends with nothing new from the person: the board has news.
    EndListen,
    /// A sentence that was just queued is refused after all: it is taken back whole, as if it
    /// had never been queued.
    Withdraw {
        sentence: u64,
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
    /// The person cut in, so the `say` says nothing. Its drawing, if it had one, has this number
    /// and is held like a stopped sentence's until their remark is over.
    CutIn {
        call: u64,
        told: Told,
        drawing: Option<u64>,
    },
    /// Too many `say`s wait to be decided, so this one is not queued.
    Full {
        call: u64,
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
    /// The stop had no words after all, so this stopped sentence is said again under a new
    /// number, with what the pen had not finished of it.
    Again {
        old: u64,
        sentence: u64,
        text: String,
    },
    /// Words threw this stopped sentence away: what the pen had not finished of it goes.
    Dropped {
        sentence: u64,
    },
    /// What the pen had not finished of this stopped sentence is finished without a word, as
    /// this new sentence. Talking doesn't touch it after this; an objection does.
    Kept {
        old: u64,
        sentence: u64,
    },
    /// An objection takes these kept drawings back.
    Scrap {
        sentences: Vec<u64>,
    },
    /// The person waits in silence while the agent is about to look something up: hold the hook's
    /// tool call once, to ask the agent to say so first.
    SayFirst {
        hook: u64,
    },
    /// For the log: the person started or stopped talking this long ago.
    Talked {
        started: bool,
        ago_ms: u64,
    },
    Settled,
    HandedOver,
    /// They stopped the agent, and it turned out they said nothing. No words will follow.
    Wordless,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Floor {
    #[default]
    Free,
    Ducked,
}

/// What the readings of one stretch of speech have shown.
#[derive(Debug, Default)]
struct Reading {
    words: Words,
    text: String,
    sure: bool,
    /// The first real word of the last reading, for the next one to agree with.
    last_first: Option<String>,
    /// The words have earned a stop: speech was sure, or two readings in a row agreed.
    earned: bool,
}

impl Reading {
    /// Takes in one more reading, and says whether it earns a stop.
    fn take(&mut self, text: &str, sure: bool) -> bool {
        let words = classify(text);
        let first = first_real(text);
        let earned =
            words == Words::Real && (sure || (first.is_some() && first == self.last_first));
        self.last_first = first;
        self.words = self.words.max(words);
        if words != Words::None {
            text.clone_into(&mut self.text);
            self.sure = sure;
        }
        self.earned |= earned;
        earned
    }
}

/// Speech that is still going on.
#[derive(Debug)]
struct Stretch {
    from_ms: u64,
    reading: Reading,
}

/// Speech that ended and whose final words are on their way.
#[derive(Debug)]
struct Closing {
    from_ms: u64,
    quiet_ms: u64,
    since_ms: u64,
    reading: Reading,
    /// The sound stalled, so speech may never have noticed the end.
    stalled: bool,
}

#[derive(Debug)]
struct Segment {
    from_ms: u64,
    text: String,
    sure: bool,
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

    /// Speech was sure of none of it, and there is little of it.
    fn doubtful(&self) -> bool {
        !self.segments.iter().any(|s| s.sure) && scrap(&self.text())
    }
}

/// A finished remark not yet handed over.
#[derive(Debug, Clone)]
struct Waiting {
    text: String,
    doubtful: bool,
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
    fn is_question(&self) -> bool {
        self.text.trim_end().ends_with(['?', '？'])
    }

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
    for_look: bool,
}

/// Whether there is a sound to tell the agent about that nobody could make out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Mumble {
    #[default]
    No,
    /// It came after a question, and the next `listen` says so.
    ToTell,
    /// Told. Another is not mentioned until there have been words.
    Told,
}

/// Whether the person is waiting for the agent to say something about their words.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Waits {
    #[default]
    No,
    /// They have said something, the agent has it, and it hasn't spoken since.
    ForAnAnswer,
    /// The same, and a tool call was already held to ask for one.
    Asked,
}

/// Words that went out with a `say`, a `look` or a hook, and that the agent has said nothing
/// since. It may not have seen them: it can't until every call it made together has come back.
#[derive(Debug, Clone, Default)]
struct Owed {
    words: Vec<String>,
    /// The `listen` that was ended to say they still need an answer. There is only ever one, so
    /// an agent that chooses to stay silent can listen on.
    told_by: Option<u64>,
}

#[derive(Debug)]
struct Asking {
    call: u64,
    text: String,
    draws: Draws,
    since_ms: u64,
}

/// What a `listen`, a `say` or a hook is given of the words that waited.
#[derive(Debug)]
struct Handed {
    /// All of it, joined.
    text: String,
    /// All of it is a few words speech wasn't sure of.
    unsure: bool,
    /// Each remark by itself, when there were several.
    each: Vec<String>,
}

#[derive(Debug)]
struct Given {
    call: u64,
    remarks: Vec<Waiting>,
    cut: bool,
    not_said: Vec<String>,
}

#[derive(Debug, Default)]
pub(crate) struct Turns {
    mic_ms: u64,
    mic_at_ms: u64,
    stretch: Option<Stretch>,
    closing: VecDeque<Closing>,
    remark: Remark,
    /// Finished remarks not yet handed over.
    waiting: VecDeque<Waiting>,
    given: VecDeque<Given>,
    owed: Option<Owed>,
    /// When words last went out with a `say` or a `look`: a `say` that came before they could
    /// be read is no answer to them.
    handed_ms: Option<u64>,
    waits: Waits,
    mumble: Mumble,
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
    /// Sentences words stopped, in order, until it is known that there were words.
    held: Vec<u64>,
    /// Sentences thrown away that the agent hasn't been told of.
    unsaid: Vec<String>,
    /// What the last sentence queued changed, so that it can be taken back.
    before_queue: Option<withdraw::Before>,
    /// Of those held, the drawings of a `say` that was cut in: they never had a voice to stop.
    cut_drawings: Vec<u64>,
    /// Drawings of stopped sentences that are being finished without a word, by their number.
    /// Talking doesn't stop or duck them.
    kept: Vec<u64>,
    /// Somebody objected since the agent last asked for something.
    objected: bool,
    /// Speech was told it may forget the sound up to here.
    taken_ms: u64,
    /// The last words are in for the talking up to here.
    resolved_ms: u64,
}

impl Turns {
    /// Whether nothing of this sentence may be played or drawn any more.
    pub(crate) fn is_dead(&self, sentence: u64) -> bool {
        sentence <= self.dead && !self.kept.contains(&sentence)
    }

    /// Whether this sentence was stopped and may yet be said again, so that what the pen has
    /// of it is kept.
    pub(crate) fn is_held(&self, sentence: u64) -> bool {
        self.held.contains(&sentence)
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
            Input::Unclear => self.unclear(),
            Input::Talking { at_ms } => self.talking(at_ms, out),
            Input::Quiet { at_ms } => self.quiet(clock, at_ms, false, out),
            Input::Heard {
                from_ms,
                until_ms,
                text,
                sure,
                settled,
            } => {
                if settled {
                    self.settled(from_ms, until_ms, &text, sure, out);
                } else {
                    self.partial(from_ms, &text, sure, out);
                }
            }
            Input::Listen { call, for_look } => self.listen(clock, call, for_look, out),
            Input::Say { call, text, draws } => {
                if self.says.len() < MOST_SAYS {
                    self.says.push_back(Asking {
                        call,
                        text,
                        draws,
                        since_ms: clock.now_ms,
                    });
                } else {
                    out.push(Output::Full { call });
                }
            }
            Input::Cancel { call } => self.cancel(call),
            Input::Withdraw { sentence } => self.withdraw(sentence),
            Input::EndListen => self.end_listen(out),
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
                    // One it played to its end before a stop reached it is not to be said again.
                    let heard = found.number == sentence && self.held.contains(&found.number);
                    if found.number <= sentence && (found.ended.is_none() || heard) {
                        found.ended = Some(Ended::Played);
                    }
                }
                self.held.retain(|number| *number != sentence);
                self.kept.retain(|number| *number > sentence);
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
                self.held.retain(|number| *number != sentence);
                self.kept.retain(|number| *number != sentence);
            }
            Input::PageLost => {
                self.kept.clear();
                self.lose(out);
            }
            Input::SpeechLost => {
                self.lose(out);
                let now = self.mic_ms;
                if self.stretch.is_some() {
                    self.quiet(clock, now, true, out);
                }
                while let Some(closing) = self.closing.pop_front() {
                    self.give_up(&closing, out);
                }
            }
        }
    }

    fn listen(&mut self, clock: Clock, call: u64, for_look: bool, out: &mut Vec<Output>) {
        // With new words ready, it gets those, and the older ones need no reminder.
        let ready = !self.busy() && self.hook.is_none() && !self.waiting.is_empty();
        if !for_look && !ready && self.remind(call, out) {
            return;
        }
        if let Some(old) = self.listening.replace(Listening {
            call,
            until_ms: clock.now_ms.saturating_add(LISTEN_MS),
            for_look,
        }) {
            out.push(Output::Listened {
                call: old.call,
                told: Told::default(),
            });
        }
    }

    /// Ends a waiting `listen` at once, with nothing from the person: the board has news.
    fn end_listen(&mut self, out: &mut Vec<Output>) {
        if self.busy() || self.hook.is_some() || !self.waiting.is_empty() {
            return;
        }
        let Some(call) = self.listening.take_if(|l| !l.for_look).map(|l| l.call) else {
            return;
        };
        let told = self.told(call, None);
        out.push(Output::Listened { call, told });
    }

    /// Ends the `listen` call to say that words it never returned still need an answer, unless
    /// that was done for them before.
    fn remind(&mut self, call: u64, out: &mut Vec<Output>) -> bool {
        let Some(owed) = &mut self.owed else {
            return false;
        };
        if owed.told_by.is_some() {
            return false;
        }
        owed.told_by = Some(call);
        out.push(Output::Listened {
            call,
            told: Told {
                answer_first: Some(owed.words.join(" ")),
                ..Told::default()
            },
        });
        true
    }

    /// Words went out some other way than as what a `listen` returned. A `listen` that already
    /// waits ends at once: it may have been sent with the very call that took them.
    /// A sound nobody could make out only matters as an answer to a question the person has
    /// heard: then the agent can ask what it was.
    fn unclear(&mut self) {
        let asked = self
            .sentences
            .iter()
            .rev()
            .find(|sentence| !sentence.text.is_empty())
            .is_some_and(|last| last.ended == Some(Ended::Played) && last.is_question());
        let nothing_else = !self.busy() && !self.live() && self.waiting.is_empty();
        if asked && nothing_else && self.mumble == Mumble::No {
            self.mumble = Mumble::ToTell;
        }
    }

    /// Their words reached the agent. Unsure ones it may rightly leave unanswered.
    const fn reached(&mut self, unsure: bool) {
        if !unsure {
            self.waits = Waits::ForAnAnswer;
        }
    }

    /// Whether a `say` or a sentence is under way, or the person has the floor.
    pub(crate) fn quiet_all_round(&self) -> bool {
        !self.busy() && !self.live() && self.says.is_empty() && self.kept.is_empty()
    }

    fn owe(&mut self, words: String, out: &mut Vec<Output>) {
        let owed = self.owed.get_or_insert_default();
        owed.words.push(words);
        owed.told_by = None;
        if let Some(call) = self
            .listening
            .as_ref()
            .filter(|l| !l.for_look)
            .map(|l| l.call)
        {
            self.listening = None;
            self.remind(call, out);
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

    /// Whether the person is hearing a question, with nothing queued behind it. A "yes" over it
    /// answers it.
    fn asking(&self) -> bool {
        let mut live = self.sentences.iter().filter(|s| s.ended.is_none());
        live.next()
            .is_some_and(|s| s.played_ms > 0 && s.is_question())
            && live.next().is_none()
    }

    /// Such an answer waits for the question to end, so that what the agent is told they heard
    /// of it is all of it.
    fn answered_early(&self) -> bool {
        self.live()
            && !self.waiting.is_empty()
            && self.waiting.iter().all(|r| classify(&r.text) == Words::Nod)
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
        // Kept until it is known that there were words: it may have been noise.
        let live = self.sentences.iter().filter(|s| s.ended.is_none());
        self.held.extend(live.map(|s| s.number));
        self.stop(out);
        self.remark.cut = true;
    }

    /// There were no words after all: the held sentences are said again, in order, each from
    /// its start.
    fn say_again(&mut self, out: &mut Vec<Output>) {
        let cut = std::mem::take(&mut self.cut_drawings);
        for old in std::mem::take(&mut self.held) {
            let gone = self
                .sentences
                .iter()
                .position(|s| s.number == old)
                .and_then(|at| self.sentences.remove(at))
                .map(|gone| gone.text);
            // A drawing that was only cut in has nothing to say, and may be forgotten by now.
            let Some(text) = gone.or_else(|| cut.contains(&old).then(String::new)) else {
                continue;
            };
            self.sentence = self.sentence.saturating_add(1);
            self.sentences.push_back(Sentence {
                number: self.sentence,
                text: text.clone(),
                words: Vec::new(),
                played_ms: 0,
                ended: None,
            });
            out.push(Output::Again {
                old,
                sentence: self.sentence,
                text,
            });
        }
    }

    /// Whatever was unfinished is gone.
    fn lose(&mut self, out: &mut Vec<Output>) {
        let live = self.sentences.iter().filter(|s| s.ended.is_none());
        self.held.extend(live.map(|s| s.number));
        if self.live() || self.floor == Floor::Ducked {
            self.stop(out);
        }
        // Nothing will be said again, so the agent is told what was never heard, and what they
        // had drawn is gone.
        self.settle_held(false, out);
    }

    fn talking(&mut self, at_ms: u64, out: &mut Vec<Output>) {
        if self.stretch.is_some() {
            return;
        }
        self.stretch = Some(Stretch {
            from_ms: at_ms,
            reading: Reading::default(),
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
        out.push(Output::Talked {
            started: false,
            ago_ms: self.mic_ms.saturating_sub(at_ms),
        });
        self.closing.push_back(Closing {
            from_ms: stretch.from_ms,
            quiet_ms: at_ms,
            since_ms: clock.now_ms,
            reading: stretch.reading,
            stalled,
        });
    }

    fn partial(&mut self, from_ms: u64, text: &str, sure: bool, out: &mut Vec<Output>) {
        // One about talking whose last words are in comes too late to count.
        if from_ms < self.resolved_ms || from_ms < self.taken_ms {
            return;
        }
        let Some(stretch) = &mut self.stretch else {
            return;
        };
        let earned = stretch.reading.take(text, sure);
        if classify(text) != Words::None {
            let so_far = [self.remark.text().as_str(), text].join(" ");
            out.push(Output::Hearing {
                text: so_far.trim().to_owned(),
            });
        }
        if earned && self.over_the_agent() {
            self.interrupt(out);
        }
        // Words speech is sure of that object take back what was kept, without waiting for the
        // end of the remark. A reading it isn't sure of is judged when the stretch is over.
        if earned && sure {
            self.object_to(text, out);
        }
    }

    /// Whether words now are said over the agent: it is ducked, or a sentence is still going,
    /// which happens after noise gave the voice back.
    fn over_the_agent(&self) -> bool {
        self.floor == Floor::Ducked || self.live()
    }

    fn settled(
        &mut self,
        from_ms: u64,
        until_ms: u64,
        text: &str,
        sure: bool,
        out: &mut Vec<Output>,
    ) {
        // Speech was told to forget part of what this covers after it had read it, and reads it
        // again without that part. Taking this one would say those words twice.
        if from_ms < self.taken_ms {
            return;
        }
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
                next.reading.words = next.reading.words.max(earlier.reading.words);
                next.reading.earned |= earlier.reading.earned;
            }
            answered = Some(next);
        }
        if let Some(mut closing) = answered {
            out.push(Output::Settled);
            let earned = closing.reading.take(text, sure);
            self.resolve(&closing, from_ms, text, sure, earned, out);
        }
    }

    /// The last words never came: what was last read of them has to do.
    fn give_up(&mut self, closing: &Closing, out: &mut Vec<Output>) {
        let reading = &closing.reading;
        let (text, sure, earned) = (reading.text.clone(), reading.sure, reading.earned);
        self.resolve(closing, closing.from_ms, &text, sure, earned, out);
    }

    /// A stretch of speech is over and these are its words.
    fn resolve(
        &mut self,
        closing: &Closing,
        from_ms: u64,
        text: &str,
        sure: bool,
        earned: bool,
        out: &mut Vec<Output>,
    ) {
        let words = classify(text);
        self.resolved_ms = self.resolved_ms.max(closing.quiet_ms);
        let mut keep = words != Words::None;
        // A reading covers the whole remark. One that says nothing new about it heard no words
        // in the latest talking, so it is nothing to stop the agent for.
        let new = self
            .remark
            .segments
            .last()
            .is_none_or(|segment| segment.from_ms != from_ms || segment.text != text.trim());
        if earned && new && self.over_the_agent() {
            self.interrupt(out);
        } else {
            // What was said over the agent without stopping it is dropped: a nod, or a few
            // words speech wasn't sure of. If it had already finished, "yeah" is an answer, and
            // so is a "yes" over the question it is finishing.
            if self.live() {
                keep = keep
                    && (words == Words::Real && (sure || !scrap(text))
                        || says_yes(text) && self.asking());
            }
            if self.floor == Floor::Ducked && self.stretch.is_none() && self.closing.is_empty() {
                self.floor = Floor::Free;
                out.push(Output::Resume {
                    sentence: self.sentence,
                });
            }
        }
        if keep && words == Words::Real {
            self.object_to(text, out);
        }
        if keep {
            // A later reading that reaches back covers the earlier ones.
            self.remark.segments.retain(|s| s.from_ms < from_ms);
            self.remark.segments.push(Segment {
                from_ms,
                text: text.trim().to_owned(),
                sure,
            });
            self.remark.quiet_ms = closing.quiet_ms;
            out.push(Output::Hearing {
                text: self.remark.text(),
            });
        }
        // With no words held, nothing will need this sound again. Otherwise it stays, so that
        // the next reading has the whole remark.
        if self.remark.segments.is_empty() {
            self.take_sound(closing.quiet_ms, out);
        }
    }

    /// Speech may forget the sound up to here.
    fn take_sound(&mut self, until_ms: u64, out: &mut Vec<Output>) {
        if until_ms > self.taken_ms {
            self.taken_ms = until_ms;
            out.push(Output::Taken { until_ms });
        }
    }

    fn cancel(&mut self, call: u64) {
        if self.listening.as_ref().is_some_and(|l| l.call == call) {
            self.listening = None;
        }
        self.says.retain(|say| say.call != call);
        // A reminder that never arrived has not been given.
        if let Some(owed) = &mut self.owed
            && owed.told_by == Some(call)
        {
            owed.told_by = None;
        }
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
            self.unsaid.splice(0..0, given.not_said);
            // They will be handed over again, as new.
            self.owed = None;
            self.waits = Waits::No;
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

    /// The remarks as one, and whether all of it is doubtful.
    fn joined(remarks: &VecDeque<Waiting>) -> (String, bool) {
        let texts: Vec<&str> = remarks.iter().map(|r| r.text.as_str()).collect();
        let said = texts.join(" ");
        let doubtful = remarks.iter().all(|r| r.doubtful) && scrap(&said);
        (said, doubtful)
    }

    /// The remarks one by one, in order, when there is more than one: what `each` says.
    fn each_of(remarks: &VecDeque<Waiting>) -> Vec<String> {
        if remarks.len() < 2 {
            return Vec::new();
        }
        remarks.iter().map(|r| r.text.clone()).collect()
    }

    /// Hands every waiting remark to a `listen` or a `say`.
    fn hand_over(&mut self, call: u64, out: &mut Vec<Output>) -> Option<Handed> {
        let cut = std::mem::take(&mut self.cut);
        if self.waiting.is_empty() {
            return None;
        }
        let (text, unsure) = Self::joined(&self.waiting);
        let said = Handed {
            text,
            unsure,
            each: Self::each_of(&self.waiting),
        };
        let remarks: Vec<Waiting> = self.waiting.drain(..).collect();
        if self.given.len() >= MOST_GIVEN {
            self.given.pop_front();
        }
        self.given.push_back(Given {
            call,
            remarks,
            cut,
            not_said: Vec::new(),
        });
        out.push(Output::HandedOver);
        Some(said)
    }

    /// What a `say` or `listen` is answered with.
    fn told(&mut self, call: u64, said: Option<Handed>) -> Told {
        let not_said = std::mem::take(&mut self.unsaid);
        if let Some(given) = self.given.back_mut().filter(|given| given.call == call) {
            given.not_said.clone_from(&not_said);
        }
        let heard_of_you = self.heard_of_you();
        let (said, unsure, each) = said.map_or((None, false, Vec::new()), |h| {
            (Some(h.text), h.unsure, h.each)
        });
        Told {
            said,
            unsure,
            each,
            heard_of_you,
            answer_first: None,
            not_said,
            unclear: false,
        }
    }

    fn hook_asks(&mut self, clock: Clock, hook: u64, out: &mut Vec<Output>) {
        let (said, unsure) = Self::joined(&self.waiting);
        let undecided = !self.held.is_empty() || self.answered_early();
        if self.listening.is_some() || self.hook.is_some() || undecided || said.is_empty() {
            let silent = self.waits == Waits::ForAnAnswer && self.quiet_all_round();
            if silent && self.listening.is_none() && self.hook.is_none() && said.is_empty() {
                self.waits = Waits::Asked;
                out.push(Output::SayFirst { hook });
            } else {
                out.push(Output::Hooked { hook, told: None });
            }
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
                unsure,
                each: Self::each_of(&self.waiting),
                heard_of_you: parts.join(" "),
                answer_first: None,
                not_said: self.unsaid.clone(),
                unclear: false,
            }),
        });
    }

    fn hook_acks(&mut self, hook: u64, out: &mut Vec<Output>) {
        let Some(hold) = self.hook.take_if(|hold| hold.hook == hook) else {
            return;
        };
        let shown: VecDeque<Waiting> = self
            .waiting
            .drain(..hold.count.min(self.waiting.len()))
            .collect();
        self.cut = false;
        self.unsaid.clear();
        self.sentences.retain(|sentence| sentence.ended.is_none());
        out.push(Output::HandedOver);
        if !shown.is_empty() {
            // The words came with a request to answer them: that was the one hold.
            self.waits = Waits::Asked;
            self.owe(Self::joined(&shown).0, out);
        }
    }

    fn settle(&mut self, clock: Clock, out: &mut Vec<Output>) {
        let stalled = clock.now_ms.saturating_sub(self.mic_at_ms) >= STALL_MS;
        if stalled && self.stretch.is_some() {
            self.quiet(clock, self.mic_ms, true, out);
        }
        self.noise(out);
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
            self.give_up(&closing, out);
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

    /// Whether somebody is talking. Sound that has gone on too long without a word is noise,
    /// and nobody has to wait for it to end.
    fn talking_now(&self) -> bool {
        self.stretch.as_ref().is_some_and(|stretch| {
            stretch.reading.words != Words::None
                || self.mic_ms.saturating_sub(stretch.from_ms) < NOISE_MS
        })
    }

    /// Gives the voice back when what ducked it turns out to be noise.
    fn noise(&mut self, out: &mut Vec<Output>) {
        if self.stretch.is_none() || self.talking_now() {
            return;
        }
        if self.floor == Floor::Ducked && self.closing.is_empty() {
            self.floor = Floor::Free;
            out.push(Output::Resume {
                sentence: self.sentence,
            });
        }
        if self.closing.is_empty()
            && !self.remark.open()
            && self.mic_ms.saturating_sub(self.taken_ms) >= 2 * NOISE_KEPT_MS
        {
            self.take_sound(self.mic_ms.saturating_sub(NOISE_KEPT_MS), out);
        }
    }

    /// The remark is finished once it has been quiet long enough.
    fn finish(&mut self, stalled: bool, out: &mut Vec<Output>) {
        if self.talking_now() || !self.closing.is_empty() || !self.remark.open() {
            return;
        }
        let words = self
            .remark
            .segments
            .iter()
            .any(|s| classify(&s.text) == Words::Real);
        if self.remark.segments.is_empty() {
            self.no_words(out);
            return;
        }
        let text = self.remark.text();
        let sure = self.remark.segments.last().is_some_and(|s| s.sure);
        let wait = if dangling(&text) {
            DANGLING_MS
        } else if sure && ends_sentence(&text) {
            FINISHED_SURE_MS
        } else {
            FINISHED_MS
        };
        if !stalled && self.mic_ms.saturating_sub(self.remark.quiet_ms) < wait {
            return;
        }
        // Listening noises after a stop are no reason to lose what was queued. A drawing that was
        // only cut in has no voice to lose, so what was said instead is handed over as it is.
        if !words && self.voiced_held() {
            self.no_words(out);
            return;
        }
        let doubtful = self.remark.doubtful();
        // A few words speech wasn't sure of are no reason either: what they stopped is said
        // again, and they wait for the next `listen`.
        if doubtful && self.voiced_held() && self.nothing_sure_waits() && !objects(&text) {
            self.cut = false;
            self.say_again(out);
        } else {
            self.settle_held(true, out);
        }
        self.remark = Remark::default();
        self.take_sound(self.resolved_ms, out);
        if self.waiting.len() >= MOST_WAITING {
            self.waiting.pop_front();
            if let Some(hold) = &mut self.hook {
                hold.count = hold.count.saturating_sub(1);
            }
        }
        self.mumble = Mumble::No;
        out.push(Output::Remark { text: text.clone() });
        self.waiting.push_back(Waiting { text, doubtful });
    }

    /// They stopped the agent, and then there were no words after all. There is nothing to hand
    /// over, and the agent carries on where it was.
    fn no_words(&mut self, out: &mut Vec<Output>) {
        self.remark = Remark::default();
        self.cut = self.cut && !self.waiting.is_empty();
        self.take_sound(self.resolved_ms, out);
        self.say_again(out);
        if !self.cut {
            out.push(Output::Wordless);
        }
    }

    /// Somebody is talking, or their remark isn't finished.
    fn busy(&self) -> bool {
        self.talking_now() || !self.closing.is_empty() || self.remark.open()
    }

    /// Queues each waiting `say`, or tells it the person cut in. One that can't be decided yet
    /// stays, and so do the ones behind it.
    fn answer_says(&mut self, clock: Clock, out: &mut Vec<Output>) {
        while let Some(say) = self.says.front() {
            // Nor before it is known what becomes of the sentences already stopped.
            if self.hook.is_some() || !self.held.is_empty() {
                return;
            }
            let speaking = self.talking_now() || !self.closing.is_empty();
            let long = clock.now_ms.saturating_sub(say.since_ms) >= SAY_MS;
            let call = say.call;
            // The app's own strokes are not the person's to cut in on: they are queued at once.
            let cut_in = if say.draws == Draws::Own {
                false
            } else if (!self.waiting.is_empty() && !self.only_doubt_waits()) || self.cut {
                if !speaking && self.remark.open() && !long {
                    return;
                }
                true
            } else if self.busy() {
                let readings = || {
                    let stretch = self.stretch.iter().map(|s| &s.reading);
                    stretch.chain(self.closing.iter().map(|c| &c.reading))
                };
                let real = readings().any(|r| r.words == Words::Real);
                let earned = readings().any(|r| r.earned);
                let nodding = self.floor == Floor::Ducked && !self.remark.open() && !real;
                // Unsure words hold the answer back until it is known what they are.
                if !nodding && !earned && !long {
                    return;
                }
                !nodding
            } else {
                false
            };
            let Some(say) = self.says.pop_front() else {
                return;
            };
            // Written before the agent could read the words that just went out: it answers
            // nothing, and it is not spoken.
            let cut_in = cut_in || (say.draws != Draws::Own && self.unread(say.since_ms));
            if cut_in {
                let said = self.hand_over(call, out);
                let told = self.told(call, said);
                let words = told.said.clone();
                if words.is_some() {
                    self.reached(told.unsure);
                }
                let drawing = (say.draws == Draws::Agent).then(|| self.hold_drawing());
                out.push(Output::CutIn {
                    call,
                    told,
                    drawing,
                });
                if drawing.is_some() {
                    if self.busy() {
                        // Whatever they are saying decides it, even if it turns out to be noise.
                        self.remark.cut = true;
                    } else {
                        // Their words are all in: no need to wait to know whether they object.
                        self.settle_held(true, out);
                    }
                }
                if let Some(words) = words {
                    self.handed_at(clock.now_ms);
                    self.owe(words, out);
                }
            } else {
                self.remember_before(self.sentence.saturating_add(1));
                // The app's own strokes are not the agent asking again.
                if say.draws != Draws::Own {
                    self.objected = false;
                }
                // The agent has said something since. Drawing without a word isn't that.
                if !say.text.is_empty() {
                    // Said something else: the sound is no longer what's being talked about.
                    if self.mumble == Mumble::ToTell {
                        self.mumble = Mumble::Told;
                    }
                    self.owed = None;
                    self.waits = Waits::No;
                }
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
        let free = !self.busy() && self.hook.is_none();
        let ready = free && !self.waiting.is_empty() && !self.answered_early();
        let unclear = free && !ready && !listening.for_look && self.mumble == Mumble::ToTell;
        let patient = clock.now_ms < listening.until_ms;
        if patient && !ready && !unclear {
            return;
        }
        let for_look = listening.for_look;
        self.listening = None;
        let said = if ready {
            self.hand_over(call, out)
        } else {
            None
        };
        let mut told = self.told(call, said);
        if unclear {
            self.mumble = Mumble::Told;
            told.unclear = true;
        }
        let words = told.said.clone();
        if words.is_some() {
            self.reached(told.unsure);
        }
        out.push(Output::Listened { call, told });
        if let Some(words) = words {
            if for_look {
                self.handed_at(clock.now_ms);
                self.owe(words, out);
            } else {
                self.owed = None;
            }
        }
    }
}

#[cfg(test)]
mod random;
#[cfg(test)]
mod replay;
#[cfg(test)]
mod tests;
