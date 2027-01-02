//! What happens while a call is open.

use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

use tokio::sync::{mpsc, oneshot};

use super::level::Level;
use super::status::{Ears, Facts, Person, Ready, Shown, Work, status};
use crate::app::pen::{self, Planned};
use crate::app::turns::{Draws, Input, Output};
use crate::domain::arrange::Answer;
use crate::domain::page::{Activity, CallState, FromPage, ToPage, Who, Word};
use crate::domain::ports::{SpeechEvent, SpeechLost};

use crate::domain::talk::{Planning, Reason, Told, Want, Wanted, caption};

use super::seeing::{Asker, Seeing};
use super::{
    About, Call, Held, Listened, Looked, Msg, Outside, PageOut, Sayed, Session, Started, Took,
};

/// How long `start` waits for the person to join.
const JOIN_MS: u64 = 60_000;
/// How long the page is given to take the goodbye.
const GOODBYE: Duration = Duration::from_millis(100);
/// The rate a `say` with no sound names: any the page takes.
const SILENT_RATE: u32 = 24_000;
/// The most sentences whose sound and drawing are followed.
const MOST_VOICING: usize = 64;
/// Calls numbered from here up are the app's own strokes, not the agent's.
const OWN_CALLS: u64 = u64::MAX / 2;

/// A sentence on its way to the page.
#[derive(Debug, Default)]
pub(super) struct Voicing {
    text: String,
    strokes: Vec<Planned>,
    /// The page has its `say`.
    sent: bool,
    /// What the log has said of it.
    logged: Logged,
    /// The page has played it to the end, sound and drawing.
    over: bool,
}

/// Which steps of a sentence the log has had.
#[derive(Debug, Default)]
struct Logged {
    sounded: bool,
    played: bool,
}

impl Voicing {
    /// Drawn without a word: no sound, no caption, nothing written down.
    const fn silent(&self) -> bool {
        self.text.is_empty()
    }
}

/// Whether the agent has made a call of its own yet.
#[derive(Debug, Clone, Copy)]
enum Agent {
    /// Nothing has been heard from it since the call opened.
    Absent,
    /// It has asked to listen, said something or looked. `tool` is the kind of tool it started
    /// since it last did.
    Here { tool: Option<Activity> },
}

/// How long the page must have sent sound louder than its mark for talking, with speech hearing
/// no words in it, before the bar says so.
const SILENT_MS: u64 = 3_000;
/// The same once speech has heard somebody in this call: then it is most likely only noise.
const NOISY_MS: u64 = 10_000;
/// A pause this long starts the count again, so that single noises never add up.
const APART_MS: u64 = 3_000;
/// The bar stops saying it after this long without loud sound.
const OVER_MS: u64 = 10_000;

/// Talking that brings no new words for this long is noise, or a microphone that stalled, and the
/// bar says what the agent does instead.
const WORDLESS_MS: u64 = 4_000;

/// Sound that was loud enough to be talking and that speech has heard nothing in.
#[derive(Debug, Default)]
pub(super) struct Unheard {
    /// How much of it there was in this stretch, in milliseconds.
    pub(super) ms: u64,
    last_ms: u64,
    /// It has gone on long enough to say so.
    pub(super) silent: bool,
    /// Speech has heard somebody in this call, so it works.
    heard: bool,
    /// The agent has been told, once for the call.
    pub(super) told: bool,
}

impl Unheard {
    /// More of it. `true` when it has now gone on long enough to say so.
    pub(super) const fn add(&mut self, ms: u64, now_ms: u64) -> bool {
        if now_ms.saturating_sub(self.last_ms) > APART_MS {
            self.ms = 0;
        }
        self.last_ms = now_ms;
        self.ms = self.ms.saturating_add(ms);
        let enough = if self.heard { NOISY_MS } else { SILENT_MS };
        if self.silent || self.ms < enough {
            return false;
        }
        self.silent = true;
        true
    }

    /// The bar stops saying it when the sound has stopped.
    pub(super) const fn fade(&mut self, now_ms: u64) {
        if self.silent && now_ms.saturating_sub(self.last_ms) > OVER_MS {
            self.clear();
        }
    }

    /// Whether the agent has to hear about it. Noise in a call that worked is not worth it.
    pub(super) const fn worth_telling(&self, gone: bool) -> bool {
        self.silent && !self.told && (gone || !self.heard)
    }

    /// What to tell the agent, once: the person's microphone sends sound and speech hears nothing
    /// in it.
    pub(super) fn tell(&mut self, gone: bool) -> Option<String> {
        if !self.worth_telling(gone) {
            return None;
        }
        self.told = true;
        let note = if gone {
            "Speech has stopped, so nothing the person says can be heard. Tell them, and that the call has to be started again."
        } else {
            "The person's microphone sends sound, but speech hears no words in it. Tell them you can't hear them, and ask them to check their microphone."
        };
        Some(note.to_owned())
    }

    /// Speech is new: what came before is no longer unheard.
    pub(super) const fn clear(&mut self) {
        self.ms = 0;
        self.silent = false;
    }

    /// Speech has heard somebody.
    pub(super) const fn hear(&mut self) {
        self.clear();
        self.heard = true;
    }
}

/// A hook waiting to hear whether its tool may run.
struct Hook {
    reply: oneshot::Sender<Option<Held>>,
    about: About,
}

struct Asked {
    reply: oneshot::Sender<Sayed>,
    text: String,
    boxes: Vec<Want>,
    /// Why things may lie on each other, as the agent wrote it.
    reasons: Vec<Reason>,
    at_ms: u64,
}

pub(super) struct Live {
    pub(super) call: Call,
    /// How many strokes the app has asked for itself, for numbering them clear of the calls.
    own_says: u32,
    /// Moves a cut-off should finish rather than undo, by the own `say` that finishes them: the
    /// sentence they were cut from, and their strokes.
    carrying: BTreeMap<u64, (u64, Vec<String>)>,
    /// Microphone samples handed to speech.
    pub(super) samples: u64,
    page: Option<(u64, mpsc::Sender<PageOut>)>,
    joined: bool,
    pub(super) ready: bool,
    pub(super) lost: Option<SpeechLost>,
    /// The page or speech is going, so a stop now is not the person cutting in.
    losing: bool,
    starting: Vec<(oneshot::Sender<Started>, u64)>,
    listens: HashMap<u64, oneshot::Sender<Listened>>,
    says: HashMap<u64, Asked>,
    hooks: HashMap<u64, Hook>,
    /// Whether the person is muted, and whether speech says they are talking.
    person: Person,
    /// When there was last a sign of somebody talking: speech said so, or words came.
    talked_ms: u64,
    pub(super) unheard: Unheard,
    level: Level,
    agent: Agent,
    /// What the call bar has been told about whose turn it is.
    shown: Shown,
    pub(super) seeing: Seeing,
    /// What a stroke nobody waited for left wrong on the board, for the next answer.
    untold: Vec<String>,
    /// By sentence number.
    voicing: BTreeMap<u64, Voicing>,
    /// What the person piled up, to tell the agent.
    pub(super) heap: super::heap::Heap,
}

impl Live {
    fn new(call: Call) -> Self {
        Self {
            call,
            samples: 0,
            own_says: 0,
            carrying: BTreeMap::new(),
            page: None,
            joined: false,
            ready: false,
            lost: None,
            losing: false,
            starting: Vec::new(),
            listens: HashMap::new(),
            says: HashMap::new(),
            hooks: HashMap::new(),
            person: Person::default(),
            talked_ms: 0,
            unheard: Unheard::default(),
            level: Level::default(),
            agent: Agent::Absent,
            shown: Shown::default(),
            seeing: Seeing::default(),
            untold: Vec::new(),
            voicing: BTreeMap::new(),
            heap: super::heap::Heap::default(),
        }
    }

    /// The agent has made a call of its own, so it is there, and has moved on from any tool.
    pub(super) const fn agent_is_here(&mut self) {
        self.agent = Agent::Here { tool: None };
    }

    /// Queues something for the page. `false` when the page has stopped taking it.
    /// Whether somebody is on the board.
    pub(super) const fn has_board(&self) -> bool {
        self.joined && self.page.is_some()
    }

    pub(super) fn send(&mut self, out: PageOut) -> bool {
        let Some((_, sender)) = &self.page else {
            return true;
        };
        if sender.try_send(out).is_ok() {
            return true;
        }
        // It is too far behind to catch up; it will dial again and be told the board.
        self.page = None;
        self.joined = false;
        false
    }
}

/// One line of the log for a refused call: how many faults of each rule, never which things.
fn log_refusal(at_ms: u64, refused: &pen::Refused, reasons: usize) {
    let rules: Vec<String> = refused
        .rules
        .iter()
        .map(|(rule, count)| format!("{rule}:{count}"))
        .collect();
    tracing::info!(
        step = "refused",
        t = at_ms,
        rules = rules.join(","),
        pairs = refused.pairs.len(),
        rooms = refused.rooms.len(),
        reasons,
        "timing"
    );
}

/// One line of the log: a step and when it happened, never what was said.
fn step(name: &'static str, at_ms: u64, sentence: Option<u64>) {
    tracing::info!(step = name, t = at_ms, sentence, "timing");
}

impl<O: Outside> Session<O> {
    pub(super) async fn take(&mut self, msg: Msg) {
        match msg {
            Msg::Start { reply } => self.start(reply),
            Msg::Listen { call, reply } => match &mut self.live {
                Some(live) => {
                    live.agent_is_here();
                    live.listens.insert(call, reply);
                    self.turn(Input::Listen {
                        call,
                        for_look: false,
                    });
                }
                None => {
                    reply.send(Listened::Ended).ok();
                }
            },
            Msg::Say {
                call,
                text,
                boxes,
                reasons,
                reply,
            } => self.say(call, text, (boxes, reasons), reply),
            Msg::Look { call, asked, reply } => self.look(call, asked, reply),
            Msg::Plan {
                planning,
                set_out,
                reply,
            } => {
                reply.send(self.plan(&planning, set_out)).ok();
            }
            Msg::End { done } => {
                self.end().await;
                done.send(()).ok();
            }
            Msg::Cancel { call } => self.cancelled(call),
            Msg::PageConnected { page, sender } => self.page_connected(page, sender),
            Msg::PageGone { page } => {
                if let Some(live) = &mut self.live
                    && live.page.as_ref().is_some_and(|(p, _)| *p == page)
                {
                    live.page = None;
                    live.joined = false;
                    self.page_lost();
                }
            }
            Msg::FromPage { page, message } => {
                let current = self.live.as_ref().and_then(|live| live.page.as_ref());
                if current.is_some_and(|(p, _)| *p == page) {
                    if message == (FromPage::HangUp {}) {
                        self.end().await;
                    } else {
                        self.page_says(message);
                    }
                }
            }
            Msg::Microphone { page, samples } => self.microphone(page, samples),
            Msg::Speech(event) => self.speech(event),
            Msg::HookAsks { hook, reply, about } => match &mut self.live {
                Some(live) => {
                    live.agent_is_here();
                    live.hooks.insert(hook, Hook { reply, about });
                    self.turn(Input::HookAsks { hook });
                }
                None => {
                    reply.send(None).ok();
                }
            },
            Msg::Forgot => self.forgot(),
            Msg::HookAcks { hook } => {
                self.told_for_good(Asker::Hook(hook));
                // The hook has given them the words, so a `look` has none to wait for.
                if let Some(live) = &mut self.live {
                    live.seeing.told();
                }
                self.turn(Input::HookAcks { hook });
            }
            Msg::HookDies { hook } => {
                self.untell(Asker::Hook(hook));
                self.turn(Input::HookDies { hook });
            }
        }
        self.answer_start();
        self.answer_looks();
        self.say_whose_turn();
    }

    /// The page has sent this much sound louder than its own mark for talking. If speech has
    /// heard no words in it for long enough, the bar says so and the agent is told once.
    fn loud(&mut self, ms: u64) {
        let sounding = self.facts().is_some_and(|facts| facts.work.sounding);
        let now = self.now_ms();
        let Some(live) = &mut self.live else { return };
        let gone = live.lost.is_some();
        // Muted sound is silence, and the agent's own voice may come back into the microphone.
        // While speech loads the bar says "getting ready".
        if live.person.muted || sounding || !(live.ready || gone) {
            return;
        }
        if !live.unheard.add(ms, now) {
            return;
        }
        tracing::warn!(
            unheard_ms = live.unheard.ms,
            speech_gone = gone,
            "the microphone sends sound and speech hears no words in it"
        );
        if live.unheard.worth_telling(gone) {
            self.turn(Input::EndListen);
        }
    }

    /// Sound from the person's microphone.
    fn microphone(&mut self, page: u64, samples: Vec<i16>) {
        if let Some(live) = &mut self.live
            && live.page.as_ref().is_some_and(|(p, _)| *p == page)
        {
            let count = u64::try_from(samples.len()).unwrap_or(0);
            live.samples = live.samples.saturating_add(count);
            if let Some(report) = live.level.add(&samples) {
                tracing::info!(
                    step = "sound",
                    rms = report.rms,
                    peak = report.peak,
                    unheard_ms = live.unheard.ms,
                    "levels of the microphone, in the last 10 seconds"
                );
            }
            live.call.speech.microphone(samples);
            self.turn(Input::Tick);
        }
    }

    /// The agent gave up on a call.
    fn cancelled(&mut self, call: u64) {
        if let Some(live) = &mut self.live {
            live.listens.remove(&call);
            live.says.remove(&call);
            live.seeing.cancel(call);
            self.untell(Asker::Call(call));
            self.unsee(call);
            self.turn(Input::Cancel { call });
        }
    }

    pub(super) fn tick(&mut self) {
        self.turn(Input::Tick);
        self.heap_tick();
        self.answer_start();
        self.answer_looks();
        self.say_whose_turn();
    }

    /// What the call bar should say now, told to the page when it changes.
    fn facts(&self) -> Option<Facts> {
        let live = self.live.as_ref()?;
        let quiet = self.turns.quiet_all_round();
        let unfinished = |(number, voicing): (&u64, &Voicing)| {
            !voicing.over && !self.turns.is_dead(*number) && !self.turns.is_held(*number)
        };
        let mut sounding = false;
        let mut drawing = false;
        for (_, voicing) in live.voicing.iter().filter(|entry| unfinished(*entry)) {
            sounding |= voicing.sent && !voicing.silent();
            drawing |= !voicing.strokes.is_empty();
        }
        Some(Facts {
            joined: live.joined && live.page.is_some(),
            ears: if live.lost.is_some() {
                Ears::Gone
            } else if live.unheard.silent {
                Ears::Deaf
            } else {
                Ears::Fine
            },
            listening: !live.listens.is_empty(),
            ready: Ready {
                microphone: live.samples > 0,
                speech: live.ready,
                agent: matches!(live.agent, Agent::Here { .. }),
            },
            person: Person {
                talking: live.person.talking
                    && self.now_ms().saturating_sub(live.talked_ms) < WORDLESS_MS,
                ..live.person
            },
            work: Work {
                // What the turns don't know of is over, whatever the page has or hasn't said.
                sounding: sounding && !quiet,
                under_way: !quiet,
                drawing: drawing && !quiet,
            },
            tool: match live.agent {
                Agent::Here { tool } => tool,
                Agent::Absent => None,
            },
        })
    }

    fn say_whose_turn(&mut self) {
        let now = self.now_ms();
        if let Some(live) = &mut self.live {
            live.unheard.fade(now);
        }
        let wanted = self.facts().as_ref().and_then(status);
        let Some(live) = &mut self.live else { return };
        if let Some((status, times)) = live.shown.next(wanted, now)
            && !live.send(PageOut::Message(ToPage::Status { status, times }))
        {
            self.page_lost();
        }
    }

    fn start(&mut self, reply: oneshot::Sender<Started>) {
        if self.live.is_none() {
            match self.outside.open(self.handle.clone()) {
                Ok(call) => {
                    self.turns.new_call();
                    self.scene = crate::scene::Scene::default();
                    self.book = crate::app::layout::Book::default();
                    let link = (!call.opened).then(|| call.link.clone());
                    let note = call.journal.trouble();
                    self.live = Some(Live::new(call));
                    step("call_opened", self.now_ms(), None);
                    if let Some(link) = link {
                        // Waiting would be pointless: nobody has the link yet.
                        reply.send(Started::Waiting { link, note }).ok();
                        return;
                    }
                }
                Err(why) => {
                    reply.send(Started::Failed(why)).ok();
                    return;
                }
            }
        }
        let until = self.now_ms().saturating_add(JOIN_MS);
        if let Some(live) = &mut self.live {
            live.starting.push((reply, until));
        }
    }

    fn answer_start(&mut self) {
        let now = self.now_ms();
        let Some(live) = &mut self.live else { return };
        if live.starting.is_empty() {
            return;
        }
        let note = live.call.journal.trouble();
        let mut waiting = Vec::new();
        for (reply, until) in live.starting.drain(..) {
            let answer = if let Some(lost) = live.lost {
                Started::Failed(lost.why().to_owned())
            } else if live.joined && live.ready {
                Started::Joined { note: note.clone() }
            } else if now < until {
                waiting.push((reply, until));
                continue;
            } else if live.joined {
                Started::Joined {
                    note: Some("speech is still loading".to_owned()),
                }
            } else {
                Started::Waiting {
                    link: live.call.link.clone(),
                    note: note.clone(),
                }
            };
            reply.send(answer).ok();
        }
        live.starting = waiting;
    }

    fn say(
        &mut self,
        call: u64,
        text: String,
        (boxes, reasons): (Vec<Want>, Vec<Reason>),
        reply: oneshot::Sender<Sayed>,
    ) {
        let at_ms = self.now_ms();
        let ended = self.ended;
        let Some(live) = &mut self.live else {
            let answer = if ended {
                Sayed::Ended
            } else {
                Sayed::Refused("no call is open; call start first".to_owned())
            };
            reply.send(answer).ok();
            return;
        };
        let refusal = if let Some(lost) = live.lost {
            Some(lost.why())
        } else if !live.joined {
            Some("nobody is on the board yet; call listen to wait for them")
        } else {
            None
        };
        if let Some(why) = refusal {
            reply.send(Sayed::Refused(why.to_owned())).ok();
            return;
        }
        // The app's own strokes are not the agent.
        if call < OWN_CALLS {
            live.agent_is_here();
        }
        // Checked before the voice is made, so that a refused sentence is not said at all.
        if !boxes.is_empty() {
            let wants = pen::spoken(&self.scene, &self.book, boxes.clone());
            if let Err(refused) = pen::check_call(
                &self.scene,
                &self.book,
                &text,
                &wants,
                &reasons,
                self.shapes,
            ) {
                log_refusal(at_ms, &refused, reasons.len());
                reply.send(Sayed::Refused(refused.why)).ok();
                return;
            }
        }
        if !reasons.is_empty() {
            tracing::info!(step = "reasons_given", count = reasons.len(), "timing");
        }
        let Some(live) = &mut self.live else { return };
        let has_boxes = !boxes.is_empty();
        live.says.insert(
            call,
            Asked {
                reply,
                text: text.clone(),
                boxes,
                reasons,
                at_ms,
            },
        );
        // The app's own strokes are numbered from the top, and are not the agent asking again.
        let draws = if call >= OWN_CALLS {
            Draws::Own
        } else if has_boxes {
            Draws::Agent
        } else {
            Draws::Nothing
        };
        self.turn(Input::Say { call, text, draws });
    }

    /// Lays a diagram out. Nothing is drawn: the pen does that, a part at a time.
    fn plan(&mut self, planning: &Planning, set_out: Option<Answer>) -> Took {
        if let Some(live) = &mut self.live {
            live.agent_is_here();
        }
        if self.live.is_none() {
            return if self.ended {
                Took::Ended
            } else {
                Took::Refused("no call is open; call start first".to_owned())
            };
        }
        match self.book.take_in(&self.scene, planning, set_out) {
            Ok(mut stock) => {
                for (rule, times) in &stock.broke {
                    tracing::warn!(rule, times, "a layout could not keep a promise");
                }
                self.glide(&stock.name, stock.relaid);
                // What the move did to the rest of the board, unless the plan says it already.
                let untold = self
                    .live
                    .as_mut()
                    .map(|live| std::mem::take(&mut live.untold))
                    .unwrap_or_default();
                let new: Vec<String> = untold
                    .into_iter()
                    .filter(|note| !stock.problems.iter().any(|told| note.contains(told)))
                    .collect();
                stock.problems.extend(new);
                Took::Planned(stock)
            }
            Err(why) => Took::Refused(why),
        }
    }

    /// After a plan changed, the pen takes what is on the board to its new places without a
    /// word: everything if it was laid out afresh, else the arrows that now go another way.
    fn glide(&mut self, name: &str, relaid: bool) {
        let target = self
            .book
            .get(name)
            .and_then(|d| self.book.diagrams.get(d))
            .and_then(|d| d.to_glide(&self.scene, relaid));
        let Some(target) = target else { return };
        let wanted = Wanted::Move {
            target,
            place: None,
            diagram: Some(name.to_owned()),
        };
        let want = Want {
            they_asked: false,
            wanted,
            on_word: None,
        };
        // Nobody waits for the answer: it is the app's own stroke.
        let (reply, _) = oneshot::channel();
        let Some(live) = &mut self.live else { return };
        live.own_says = live.own_says.saturating_add(1);
        let call = u64::MAX.saturating_sub(u64::from(live.own_says));
        self.say(call, String::new(), (vec![want], Vec::new()), reply);
    }

    fn page_connected(&mut self, page: u64, sender: mpsc::Sender<PageOut>) {
        let Some(live) = &mut self.live else { return };
        live.joined = false;
        live.person = Person::default();
        live.talked_ms = 0;
        live.shown.forget_page();
        if let Some((_, old)) = live.page.take() {
            old.try_send(PageOut::Moved).ok();
            self.page_lost();
        }
        if let Some(live) = &mut self.live {
            live.page = Some((page, sender));
        }
        let shapes = self.scene.shapes();
        let images: Vec<(String, String)> = self
            .scene
            .images()
            .map(|(id, data)| (id.clone(), data.clone()))
            .collect();
        if let Some(live) = &mut self.live {
            // Before the board, so that what shows them has them.
            for (id, data) in images {
                live.send(PageOut::Message(ToPage::Image { id, data }));
            }
            live.send(PageOut::Message(ToPage::Board { shapes }));
            live.send(PageOut::Message(ToPage::Call {
                state: CallState::Waiting,
            }));
        }
    }

    /// Nothing unfinished will be played or drawn.
    fn page_lost(&mut self) {
        self.lose(Input::PageLost);
        if self.scene.drop_unfinished(|_| true) {
            self.save_board();
        }
    }

    /// Lets `turns` know something is gone. It stops what was unfinished, which nobody asked for.
    fn lose(&mut self, input: Input) {
        if let Some(live) = &mut self.live {
            live.losing = true;
        }
        self.turn(input);
        if let Some(live) = &mut self.live {
            live.losing = false;
        }
    }

    pub(super) fn save_board(&mut self) {
        if let Some(live) = &mut self.live {
            live.call.journal.board(&self.scene.shapes());
        }
    }

    fn page_says(&mut self, message: FromPage) {
        let now = self.now_ms();
        let Some(live) = &mut self.live else { return };
        match message {
            FromPage::Join {} => {
                live.joined = true;
                live.send(PageOut::Message(ToPage::Call {
                    state: CallState::Open,
                }));
            }
            // Muted sound still arrives, as silence.
            FromPage::Mute { on } => {
                live.person.muted = on;
                live.person.talking &= !on;
            }
            FromPage::HangUp {} => {}
            FromPage::Loud { ms } => self.loud(ms),
            FromPage::Progress {
                sentence,
                played_ms,
                finished,
            } => {
                if played_ms > 0
                    && let Some(voicing) = live.voicing.get_mut(&sentence)
                    && !voicing.logged.played
                {
                    voicing.logged.played = true;
                    step(
                        "first_sound_played",
                        now.saturating_sub(played_ms),
                        Some(sentence),
                    );
                }
                if self.scene.finish(&finished) {
                    self.save_board();
                }
                self.turn(Input::Progress {
                    sentence,
                    played_ms,
                });
            }
            // Only `finished` says what the pen has drawn: it may still be at it.
            FromPage::Played { sentence } => {
                if let Some(voicing) = live.voicing.get_mut(&sentence) {
                    voicing.over = true;
                }
                self.turn(Input::Played { sentence });
            }
            FromPage::Stopped {
                sentence,
                played_ms,
                finished,
            } => {
                step("stopped", now, Some(sentence));
                self.scene.finish(&finished);
                // What may be said again keeps its strokes until that is known.
                let turns = &self.turns;
                let (_, going) = self.scene.drop_unfinished_going_on(|n| {
                    n <= sentence && !turns.is_held(n) && !turns.is_kept(n)
                });
                for (old, shapes) in going {
                    self.carry_on(old, shapes);
                }
                self.save_board();
                self.turn(Input::Progress {
                    sentence,
                    played_ms,
                });
            }
            FromPage::Shapes { changed, removed } => {
                live.heap.moved(now);
                self.scene.person(changed, &removed);
                self.save_board();
                self.want_picture();
            }
            FromPage::Drawn {
                changed,
                removed,
                left,
                stepped,
            } => {
                self.scene.left_alone(&left);
                // Before the elements are read, so they are read against what they show.
                for (shape, mark) in self.scene.stepped(&stepped) {
                    self.book.moved_to(&shape, &mark);
                }
                self.scene.drawn(changed, &removed);
                self.save_board();
            }
            FromPage::View { .. }
            | FromPage::Picture { .. }
            | FromPage::Image { .. }
            | FromPage::ImageLost { .. } => {
                self.page_shows(message);
            }
        }
    }

    fn speech(&mut self, event: SpeechEvent) {
        let now = self.now_ms();
        let Some(live) = &mut self.live else { return };
        match event {
            SpeechEvent::Ready => {
                live.ready = true;
                live.unheard.clear();
            }
            SpeechEvent::Talking { at_ms } => {
                live.person.talking = !live.person.muted;
                live.talked_ms = now;
                live.unheard.hear();
                self.turn(Input::Talking { at_ms });
            }
            SpeechEvent::Quiet { at_ms } => {
                live.person.talking = false;
                self.turn(Input::Quiet { at_ms });
            }
            SpeechEvent::Heard {
                from_ms,
                until_ms,
                text,
                sure,
                settled,
            } => self.turn(Input::Heard {
                from_ms,
                until_ms,
                text,
                sure,
                settled,
            }),
            SpeechEvent::Unclear { .. } => self.turn(Input::Unclear),
            // Only what was heard is judged from them; the pen keeps the times it has.
            SpeechEvent::Retimed { sentence, words } => {
                self.turn(Input::Voice { sentence, words });
            }
            SpeechEvent::Voice {
                sentence,
                rate,
                words,
                length_ms,
            } => self.voice(sentence, rate, words, length_ms),
            SpeechEvent::Sound { sentence, samples } => {
                let dead = self.turns.is_dead(sentence);
                let Some(live) = &mut self.live else { return };
                let Some(voicing) = live.voicing.get_mut(&sentence) else {
                    return;
                };
                if dead || !voicing.sent {
                    return;
                }
                if !voicing.logged.sounded {
                    voicing.logged.sounded = true;
                    step("first_sound_sent", now, Some(sentence));
                }
                if !live.send(PageOut::Voice { sentence, samples }) {
                    self.page_lost();
                }
            }
            SpeechEvent::VoiceDone { sentence } => {
                if !self.turns.is_dead(sentence)
                    && live.voicing.get(&sentence).is_some_and(|v| v.sent)
                {
                    live.send(PageOut::Message(ToPage::SayDone { sentence }));
                }
            }
            SpeechEvent::Failed {
                sentence: Some(sentence),
            } => {
                tracing::warn!(sentence, "a sentence could not be made");
                if live.voicing.remove(&sentence).is_some_and(|v| v.sent) {
                    live.send(PageOut::Message(ToPage::SayDone { sentence }));
                }
                if self.scene.drop_unfinished(|n| n == sentence) {
                    self.save_board();
                }
                self.turn(Input::Failed { sentence });
                self.send_silent();
            }
            SpeechEvent::Failed { sentence: None } => {
                tracing::warn!("speech reported a failure");
            }
            SpeechEvent::Restarted => {
                live.ready = false;
                live.unheard.clear();
                live.person.talking = false;
                self.lose(Input::SpeechLost);
            }
            SpeechEvent::Lost(lost) => {
                tracing::error!(why = lost.why(), "speech is gone");
                live.lost = Some(lost);
                self.lose(Input::SpeechLost);
            }
        }
    }

    fn voice(&mut self, sentence: u64, rate: u32, words: Vec<Word>, length_ms: u64) {
        self.turn(Input::Voice {
            sentence,
            words: words.clone(),
        });
        if self.turns.is_dead(sentence) {
            return;
        }
        let Some(live) = &mut self.live else { return };
        let Some(voicing) = live.voicing.get_mut(&sentence) else {
            return;
        };
        voicing.sent = true;
        let strokes = pen::strokes(&self.scene, &voicing.strokes, &words);
        let text = voicing.text.clone();
        live.call.journal.words(Who::Agent, &text);
        let taken = live.send(PageOut::Message(ToPage::Say {
            sentence,
            text: caption(&text),
            rate,
            words,
            length_ms,
            strokes,
            kept: false,
        }));
        self.save_board();
        if !taken {
            self.page_lost();
        }
        self.send_silent();
    }

    /// Lets `turns` take something in, and does what it says.
    pub(super) fn turn(&mut self, input: Input) {
        if self.live.is_none() {
            return;
        }
        let clock = self.clock();
        for output in self.turns.step(clock, input) {
            self.act(output);
        }
    }

    fn act(&mut self, output: Output) {
        let now = self.now_ms();
        let Some(live) = &mut self.live else { return };
        let mut taken = true;
        let mut carry: Vec<(u64, Vec<String>)> = Vec::new();
        match output {
            Output::Duck { sentence } => {
                step("duck_sent", now, Some(sentence));
                taken = live.send(PageOut::Message(ToPage::Duck { sentence }));
            }
            Output::Resume { sentence } => {
                taken = live.send(PageOut::Message(ToPage::Resume { sentence }));
            }
            Output::SayFirst { hook } => self.say_first(hook),
            Output::Again {
                old,
                sentence,
                text,
            } => self.say_again(old, sentence, text),
            Output::Dropped { sentence } => self.thrown_away(sentence),
            Output::Kept { old, sentence } => self.kept_on(old, sentence),
            Output::Scrap { sentences } => self.scrapped(&sentences),
            Output::Stop { sentence } => {
                live.call.speech.cancel(sentence);
                step("stop_sent", now, Some(sentence));
                taken = live.send(PageOut::Message(ToPage::Stop {
                    sentence,
                    kept: false,
                }));
                if !live.losing {
                    live.seeing.cut();
                }
                // Strokes the page never had go now; for the others it says what it finished.
                let unsent: Vec<u64> = live
                    .voicing
                    .iter()
                    .filter(|(n, v)| {
                        **n <= sentence
                            && !v.sent
                            && !self.turns.is_held(**n)
                            && !self.turns.is_kept(**n)
                    })
                    .map(|(n, _)| *n)
                    .collect();
                let (_, going) = self.scene.drop_unfinished_going_on(|n| unsent.contains(&n));
                carry.extend(going);
            }
            Output::Queued { call, sentence } => self.queued(call, sentence),
            Output::CutIn {
                call,
                told,
                drawing,
            } => self.cut_in(call, told, drawing),
            Output::Full { call } => {
                if let Some(asked) = live.says.remove(&call) {
                    asked.reply.send(Sayed::Full).ok();
                }
            }
            Output::Listened { call, told } => self.listened(call, told),
            Output::Hooked { hook, told } => self.hooked(hook, told),
            Output::Taken { until_ms } => live.call.speech.taken(until_ms),
            Output::Hearing { text } => {
                live.talked_ms = now;
                taken = live.send(PageOut::Message(ToPage::Caption {
                    who: Who::You,
                    text,
                }));
            }
            Output::Remark { text } => {
                live.call.journal.words(Who::You, &text);
            }
            Output::Talked { started, ago_ms } => {
                let name = if started { "talking" } else { "person_stopped" };
                step(name, now.saturating_sub(ago_ms), None);
            }
            Output::Settled => step("words_settled", now, None),
            Output::HandedOver => step("words_handed_over", now, None),
            Output::Wordless => self.wordless(),
        }
        for (old, shapes) in carry {
            self.carry_on(old, shapes);
        }
        if !taken {
            self.page_lost();
        }
    }

    /// A cut-off move that would leave the board worse if it went back goes on to its end, as a
    /// stroke of the app's own and with no words.
    fn carry_on(&mut self, old: u64, shapes: Vec<String>) {
        let Some(live) = &mut self.live else { return };
        live.own_says = live.own_says.saturating_add(1);
        let call = u64::MAX.saturating_sub(u64::from(live.own_says));
        live.carrying.insert(call, (old, shapes));
        tracing::info!(step = "cut_off_went_on", "timing");
        let (reply, _) = oneshot::channel();
        self.say(call, String::new(), (Vec::new(), Vec::new()), reply);
    }

    /// What stopped the agent was no words after all, so a `look` has none to wait for.
    fn wordless(&mut self) {
        let Some(live) = &mut self.live else { return };
        live.seeing.told();
        for (call, reply) in live.seeing.all_waiting_for_words() {
            self.turn(Input::Cancel { call });
            let news = self.news(Asker::Call(call));
            if reply.send(Looked::CutIn(Told::default(), news)).is_err() {
                self.untell(Asker::Call(call));
            }
        }
    }

    fn cut_in(&mut self, call: u64, told: Told, drawing: Option<u64>) {
        let mut news = self.news(Asker::Call(call));
        let Some(live) = &mut self.live else { return };
        live.seeing.told();
        let Some(asked) = live.says.remove(&call) else {
            // Nobody takes it, so it is still to be told.
            self.untell(Asker::Call(call));
            return;
        };
        let boxes = pen::spoken(&self.scene, &self.book, asked.boxes.clone());
        match drawing.filter(|_| !self.turns.objected()) {
            // The words are not said, but the drawing is made without them, unless the person
            // objects: it waits for the end of their remark.
            Some(sentence) => {
                let shapes = &mut self.shapes;
                let placed = pen::attempt(
                    &mut self.scene,
                    &mut self.book,
                    sentence,
                    "",
                    &boxes,
                    &asked.reasons,
                    || {
                        *shapes = shapes.saturating_add(1);
                        format!("s{shapes}")
                    },
                );
                match placed {
                    Ok((strokes, _)) => {
                        if let Some(live) = &mut self.live {
                            live.voicing.insert(
                                sentence,
                                Voicing {
                                    strokes,
                                    ..Voicing::default()
                                },
                            );
                        }
                    }
                    Err(refused) => {
                        log_refusal(asked.at_ms, &refused, asked.reasons.len());
                        news.note = Some(format!("not drawn, {}", refused.why));
                    }
                }
                news.still_drawing = self.still_drawing(Some(sentence));
            }
            // They object, so none of it is on the board, and the agent may think it is.
            None => {
                for name in boxes.iter().filter_map(|w| pen::naming(&w.wanted)) {
                    let name = format!("\"{}\"", name.replace('"', "'"));
                    if !news.not_drawn.contains(&name) {
                        news.not_drawn.push(name);
                    }
                }
            }
        }
        if asked.reply.send(Sayed::CutIn(told, news)).is_err() {
            self.untell(Asker::Call(call));
            self.turn(Input::Cancel { call });
        }
    }

    fn listened(&mut self, call: u64, told: Told) {
        let news = self.news(Asker::Call(call));
        let Some(live) = &mut self.live else { return };
        if told.said.is_some() {
            live.seeing.told();
        }
        let taken = if let Some(reply) = live.listens.remove(&call) {
            reply.send(Listened::Said(Box::new(told), news)).is_ok()
        } else if let Some(reply) = live.seeing.waiting_for_words(call) {
            reply.send(Looked::CutIn(told, news)).is_ok()
        } else {
            false
        };
        if !taken {
            // Nobody is there to take the words, so they are still to be told.
            self.untell(Asker::Call(call));
            self.turn(Input::Cancel { call });
        }
    }

    fn hooked(&mut self, hook: u64, told: Option<Told>) {
        let told = told.map(|told| (told, self.news(Asker::Hook(hook))));
        let Some(live) = &mut self.live else { return };
        let Some(waiting) = live.hooks.remove(&hook) else {
            self.untell(Asker::Hook(hook));
            return;
        };
        // The tool runs: the call bar says what kind of thing it is, unless something else is said.
        if told.is_none()
            && let About::Tool(Some(what)) = waiting.about
        {
            live.agent = Agent::Here { tool: Some(what) };
        }
        let answer = told.map(|(told, news)| Held::Words(Box::new(told), news));
        if waiting.reply.send(answer).is_err() {
            self.untell(Asker::Hook(hook));
            self.turn(Input::HookDies { hook });
        }
    }

    fn say_first(&mut self, hook: u64) {
        let Some(live) = &mut self.live else { return };
        if let Some(waiting) = live.hooks.remove(&hook) {
            waiting.reply.send(Some(Held::SayFirst)).ok();
        }
    }

    /// Says a stopped sentence again, with what the pen had not finished of it.
    fn say_again(&mut self, old: u64, sentence: u64, text: String) {
        let Some(live) = &mut self.live else { return };
        let strokes = live
            .voicing
            .remove(&old)
            .map_or_else(Vec::new, |v| v.strokes);
        self.scene.renumber(old, sentence);
        // What was drawn without a word is drawn again without one.
        if !text.is_empty() {
            live.call.speech.speak(sentence, &text);
        }
        live.voicing.insert(
            sentence,
            Voicing {
                text,
                strokes,
                ..Voicing::default()
            },
        );
        self.send_silent();
    }

    fn thrown_away(&mut self, sentence: u64) {
        let Some(live) = &mut self.live else { return };
        live.voicing.remove(&sentence);
        // As a cut-off by words does: a move that going back would make worse goes on to its end.
        let (any, going) = self.scene.drop_unfinished_going_on(|n| n == sentence);
        for (old, shapes) in going {
            self.carry_on(old, shapes);
        }
        if any {
            self.save_board();
        }
    }

    /// What a stopped sentence had not finished of its drawing is finished, without a word, as a
    /// sentence of its own that talking does not stop.
    fn kept_on(&mut self, old: u64, sentence: u64) {
        let Some(live) = &mut self.live else { return };
        let strokes = live
            .voicing
            .remove(&old)
            .map_or_else(Vec::new, |v| v.strokes);
        self.scene.renumber(old, sentence);
        // The board may have changed since it was placed: what would now lie on something stays
        // off, and the agent is told, as for any cut-off.
        if !pen::recheck(&mut self.scene, sentence).is_empty() {
            tracing::info!(step = "kept_drawing_would_lie_on_something", "timing");
        }
        tracing::info!(step = "drawing_kept", sentence, "timing");
        live.voicing.insert(
            sentence,
            Voicing {
                strokes,
                ..Voicing::default()
            },
        );
        self.send_silent();
    }

    /// An objection takes back drawings that were being finished. What the page had not drawn of
    /// them goes, and the agent is told, as for any cut-off.
    fn scrapped(&mut self, sentences: &[u64]) {
        let Some(live) = &mut self.live else { return };
        let mut on_page = None;
        let mut unsent = Vec::new();
        for number in sentences {
            if live.voicing.remove(number).is_some_and(|v| v.sent) {
                on_page = on_page.max(Some(*number));
            } else {
                unsent.push(*number);
            }
        }
        // Those the page never had go now; for the others it says what it finished.
        let taken = on_page.is_none_or(|top| {
            tracing::info!(step = "kept_drawing_scrapped", "timing");
            live.send(PageOut::Message(ToPage::Stop {
                sentence: top,
                kept: true,
            }))
        });
        if self.scene.drop_unfinished(|n| unsent.contains(&n)) {
            self.save_board();
        }
        if !taken {
            self.page_lost();
        }
    }

    fn queued(&mut self, call: u64, sentence: u64) {
        let Some(live) = &mut self.live else { return };
        let Some(mut asked) = live.says.remove(&call) else {
            return;
        };
        // What they did, read before this sentence is placed, so that none of it is the pen's.
        let news = self.news(Asker::Call(call));
        asked.boxes = pen::spoken(&self.scene, &self.book, std::mem::take(&mut asked.boxes));
        let before = (!asked.boxes.is_empty()).then(|| pen::Before::of(&self.scene));
        let shapes = &mut self.shapes;
        let placed = pen::attempt(
            &mut self.scene,
            &mut self.book,
            sentence,
            &asked.text,
            &asked.boxes,
            &asked.reasons,
            || {
                *shapes = shapes.saturating_add(1);
                format!("s{shapes}")
            },
        );
        // The board can have changed since the check at `say`, so this can still be refused. It
        // ends as a refusal at arrival does: the sentence is taken back whole, not said, and the
        // agent is told why.
        let carried = self
            .live
            .as_mut()
            .and_then(|live| live.carrying.remove(&call));
        let (mut strokes, mut notes) = match placed {
            Ok(placed) => placed,
            Err(refused) => {
                log_refusal(asked.at_ms, &refused, asked.reasons.len());
                self.untell(Asker::Call(call));
                self.turn(Input::Withdraw { sentence });
                asked.reply.send(Sayed::Refused(refused.why)).ok();
                return;
            }
        };
        if let Some((old, shapes)) = carried {
            self.scene.renumber(old, sentence);
            strokes.extend(shapes.into_iter().map(Planned::at_once));
        }
        // Nobody hears the answer to a stroke of the app's own, so what it did is told later.
        let unheard = asked.reply.is_closed();
        let mut untold = Vec::new();
        if let Some(before) = before {
            if unheard {
                untold = before.wrong(&self.scene, &asked.boxes);
            } else {
                before.outcome(&self.scene, &asked.boxes, &mut notes);
            }
        }
        let Some(live) = &mut self.live else { return };
        if unheard {
            live.untold = untold;
        } else {
            notes.append(&mut live.untold);
        }
        live.seeing.changed(strokes.len());
        let silent = asked.text.is_empty();
        if !silent {
            live.call.speech.speak(sentence, &asked.text);
        }
        step("say_received", asked.at_ms, Some(sentence));
        if live.voicing.len() >= MOST_VOICING {
            live.voicing.pop_first();
        }
        live.voicing.insert(
            sentence,
            Voicing {
                text: asked.text,
                strokes,
                ..Voicing::default()
            },
        );
        if asked.reply.send(Sayed::Queued { notes, news }).is_err() {
            self.untell(Asker::Call(call));
        }
        self.send_silent();
    }

    /// Hands the page the silent drawings whose turn has come: each goes after the sentences
    /// before it, which wait for their sound.
    fn send_silent(&mut self) {
        loop {
            let Some(live) = &mut self.live else { return };
            let Some((&sentence, voicing)) = live.voicing.iter_mut().find(|(_, v)| !v.sent) else {
                return;
            };
            // One the person has stopped never goes, and holds nothing up. Nor does one whose
            // fate is not known yet: it is kept, dropped or said again when their remark is over.
            if self.turns.is_dead(sentence) || self.turns.is_held(sentence) {
                voicing.sent = true;
                continue;
            }
            if !voicing.silent() {
                return;
            }
            voicing.sent = true;
            let strokes = pen::strokes(&self.scene, &voicing.strokes, &[]);
            let kept = self.turns.is_kept(sentence);
            let taken = live.send(PageOut::Message(ToPage::Say {
                sentence,
                text: String::new(),
                rate: SILENT_RATE,
                words: Vec::new(),
                length_ms: 0,
                strokes,
                kept,
            })) && live.send(PageOut::Message(ToPage::SayDone { sentence }));
            self.save_board();
            if !taken {
                self.page_lost();
                return;
            }
        }
    }

    /// Ends the call, if one is open. Everything it started is stopped.
    pub(super) async fn end(&mut self) {
        let Some(mut live) = self.live.take() else {
            return;
        };
        self.ended = true;
        live.send(PageOut::Message(ToPage::Call {
            state: CallState::Ended,
        }));
        live.call.journal.board(&self.scene.shapes());
        for (_, reply) in live.listens.drain() {
            reply.send(Listened::Ended).ok();
        }
        for (_, asked) in live.says.drain() {
            asked.reply.send(Sayed::Ended).ok();
        }
        for (_, waiting) in live.hooks.drain() {
            waiting.reply.send(None).ok();
        }
        live.seeing.end();
        for (reply, _) in live.starting.drain(..) {
            reply
                .send(Started::Failed("the call ended".to_owned()))
                .ok();
        }
        live.page = None;
        tokio::time::sleep(GOODBYE).await;
        let Call {
            speech,
            page,
            hooks,
            ..
        } = live.call;
        hooks.close().await;
        page.close().await;
        speech.close().await;
        self.turns.new_call();
        step("call_ended", self.now_ms(), None);
    }
}
