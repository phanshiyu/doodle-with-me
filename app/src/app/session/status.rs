//! What the call bar says about whose turn it is: one answer from what the call knows, and the
//! rule that an answer stays on show for a moment before the next one.

use crate::domain::page::{Activity, Need, Status, Trouble};

/// How long a status stays before another one replaces it, unless somebody is talking.
pub(super) const STAYS_MS: u64 = 400;

/// What the call has got ready. Each is a reason to say "getting ready".
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Ready {
    /// Sound from the microphone has reached the app.
    pub(super) microphone: bool,
    pub(super) speech: bool,
    /// The agent has asked to listen, said something or looked, so it is there.
    pub(super) agent: bool,
}

/// What the person is doing, as far as the app knows.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Person {
    pub(super) muted: bool,
    /// Speech says somebody is talking.
    pub(super) talking: bool,
}

/// What the agent is doing.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Work {
    /// A sentence with a voice is sounding.
    pub(super) sounding: bool,
    /// Something is queued, drawn or being settled, or the person's remark has not been handed
    /// over.
    pub(super) under_way: bool,
    /// What is under way has a drawing in it.
    pub(super) drawing: bool,
}

/// Whether speech is hearing the person.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Ears {
    #[default]
    Fine,
    /// Speech died and is not coming back.
    Gone,
    /// The microphone sends sound that is loud enough to be talking, and speech has heard no
    /// words in it.
    Deaf,
}

/// Everything the answer depends on, and nothing else.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Facts {
    /// The page has joined.
    pub(super) joined: bool,
    pub(super) ears: Ears,
    /// A `listen` is open.
    pub(super) listening: bool,
    pub(super) ready: Ready,
    pub(super) person: Person,
    pub(super) work: Work,
    /// The kind of tool the agent has started since it last listened or spoke.
    pub(super) tool: Option<Activity>,
}

/// The status for these facts. None until the person has joined: the join panel says it then.
///
/// The order is the meaning: what is not ready comes first, then what the person does, then what
/// the agent does. The agent's turn is `GoAhead` only when it is listening and nothing at all is
/// under way; with no `listen` open and nothing running it is still working, never waiting.
pub(super) const fn status(facts: &Facts) -> Option<Status> {
    if !facts.joined {
        return None;
    }
    if matches!(facts.ears, Ears::Gone) {
        return Some(Status::CantHear {
            why: Trouble::SpeechGone,
        });
    }
    if !facts.ready.microphone {
        return Some(Status::GettingReady {
            waiting_for: Need::Microphone,
        });
    }
    if !facts.ready.speech {
        return Some(Status::GettingReady {
            waiting_for: Need::Speech,
        });
    }
    if !facts.ready.agent {
        return Some(Status::GettingReady {
            waiting_for: Need::Agent,
        });
    }
    if facts.person.muted {
        return Some(Status::Muted);
    }
    if matches!(facts.ears, Ears::Deaf) {
        return Some(Status::CantHear {
            why: Trouble::Silent,
        });
    }
    if facts.person.talking {
        return Some(Status::Hearing);
    }
    if facts.work.sounding {
        return Some(Status::Talking);
    }
    if facts.listening && !facts.work.under_way {
        return Some(Status::GoAhead);
    }
    Some(Status::Working {
        what: if facts.work.drawing && facts.work.under_way {
            Activity::Drawing
        } else if !facts.work.under_way
            && let Some(tool) = facts.tool
        {
            tool
        } else {
            Activity::Thinking
        },
    })
}

/// What has been shown, and when.
#[derive(Debug, Default)]
pub(super) struct Shown {
    now: Option<Status>,
    since_ms: u64,
    /// The page has been told what is shown.
    told: bool,
    counts: Counts,
}

impl Shown {
    /// What to send when the page should be told about `wanted` at `now_ms`: the status and how
    /// often this kind has been shown, or nothing.
    ///
    /// One status stays at least `STAYS_MS`, so that a quick change of facts does not flicker.
    /// Somebody talking is shown and dropped at once, and what was wanted for a moment and is
    /// gone again is never shown.
    pub(super) fn next(&mut self, wanted: Option<Status>, now_ms: u64) -> Option<(Status, u32)> {
        let Some(wanted) = wanted else {
            self.now = None;
            return None;
        };
        let Some(now) = self.now else {
            return Some(self.show(wanted, now_ms));
        };
        if !self.told {
            // A page that knows nothing is told at once, and what it is told is not counted again.
            if now != wanted {
                return Some(self.show(wanted, now_ms));
            }
            self.told = true;
            return Some((wanted, *self.counts.slot(wanted)));
        }
        if now == wanted {
            return None;
        }
        let talking = |status: Status| status == Status::Hearing;
        let stayed = now_ms.saturating_sub(self.since_ms) >= STAYS_MS;
        (stayed || talking(now) || talking(wanted)).then(|| self.show(wanted, now_ms))
    }

    const fn show(&mut self, status: Status, now_ms: u64) -> (Status, u32) {
        self.now = Some(status);
        self.told = true;
        self.since_ms = now_ms;
        let count = self.counts.slot(status);
        *count = count.saturating_add(1);
        (status, *count)
    }

    /// A new page knows nothing: what is shown is sent again, and counted no more.
    pub(super) const fn forget_page(&mut self) {
        self.told = false;
    }
}

/// How often each kind of status has been shown.
#[derive(Debug, Default)]
struct Counts {
    ready: u32,
    go_ahead: u32,
    hearing: u32,
    working: u32,
    talking: u32,
    cant_hear: u32,
    muted: u32,
}

impl Counts {
    const fn slot(&mut self, status: Status) -> &mut u32 {
        match status {
            Status::GettingReady { .. } => &mut self.ready,
            Status::GoAhead => &mut self.go_ahead,
            Status::Hearing => &mut self.hearing,
            Status::Working { .. } => &mut self.working,
            Status::Talking => &mut self.talking,
            Status::CantHear { .. } => &mut self.cant_hear,
            Status::Muted => &mut self.muted,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Everything ready, and the agent listening to nobody in particular.
    const READY: Facts = Facts {
        joined: true,
        ears: Ears::Fine,
        listening: false,
        ready: Ready {
            microphone: true,
            speech: true,
            agent: true,
        },
        person: Person {
            muted: false,
            talking: false,
        },
        work: Work {
            sounding: false,
            under_way: false,
            drawing: false,
        },
        tool: None,
    };

    type Table = Vec<(&'static str, Facts, Option<Status>)>;

    fn with(change: impl FnOnce(&mut Facts)) -> Facts {
        let mut facts = READY;
        change(&mut facts);
        facts
    }

    const fn working(what: Activity) -> Status {
        Status::Working { what }
    }

    const fn getting(need: Need) -> Status {
        Status::GettingReady { waiting_for: need }
    }

    fn check(table: Table) {
        for (name, facts, want) in table {
            assert_eq!(status(&facts), want, "{name}");
        }
    }

    #[test]
    fn before_the_call_is_ready() {
        check(vec![
            ("not joined", with(|f| f.joined = false), None),
            ("not joined, nothing ready", Facts::default(), None),
            (
                "no sound from the microphone yet",
                with(|f| f.ready.microphone = false),
                Some(getting(Need::Microphone)),
            ),
            (
                "speech still loading",
                with(|f| f.ready.speech = false),
                Some(getting(Need::Speech)),
            ),
            (
                "no agent yet",
                with(|f| f.ready.agent = false),
                Some(getting(Need::Agent)),
            ),
            (
                "the microphone comes before speech and the agent",
                with(|f| f.ready = Ready::default()),
                Some(getting(Need::Microphone)),
            ),
            (
                "speech comes before the agent",
                with(|f| {
                    f.ready.speech = false;
                    f.ready.agent = false;
                }),
                Some(getting(Need::Speech)),
            ),
            (
                "speech gone for good",
                with(|f| {
                    f.ears = Ears::Gone;
                    f.ready.speech = false;
                }),
                Some(Status::CantHear {
                    why: Trouble::SpeechGone,
                }),
            ),
            (
                "muted and not ready: ready comes first",
                with(|f| {
                    f.person.muted = true;
                    f.ready.speech = false;
                }),
                Some(getting(Need::Speech)),
            ),
            (
                "not ready and the person talks: still not ready",
                with(|f| {
                    f.person.talking = true;
                    f.ready.speech = false;
                }),
                Some(getting(Need::Speech)),
            ),
        ]);
    }

    #[test]
    fn sound_that_speech_hears_no_words_in() {
        check(vec![
            (
                "loud sound and no words",
                with(|f| f.ears = Ears::Deaf),
                Some(Status::CantHear {
                    why: Trouble::Silent,
                }),
            ),
            (
                "loud sound and no words, while the agent listens",
                with(|f| {
                    f.ears = Ears::Deaf;
                    f.listening = true;
                }),
                Some(Status::CantHear {
                    why: Trouble::Silent,
                }),
            ),
            (
                "muted: nothing is said to be missed",
                with(|f| {
                    f.ears = Ears::Deaf;
                    f.person.muted = true;
                }),
                Some(Status::Muted),
            ),
            (
                "speech is still loading, so it says so and not that",
                with(|f| {
                    f.ears = Ears::Deaf;
                    f.ready.speech = false;
                }),
                Some(getting(Need::Speech)),
            ),
            (
                "speech is gone, and that is what it says",
                with(|f| f.ears = Ears::Gone),
                Some(Status::CantHear {
                    why: Trouble::SpeechGone,
                }),
            ),
        ]);
    }

    #[test]
    fn the_person_has_the_turn() {
        check(vec![
            (
                "muted",
                with(|f| f.person.muted = true),
                Some(Status::Muted),
            ),
            (
                "muted while the agent talks",
                with(|f| {
                    f.person.muted = true;
                    f.work.sounding = true;
                }),
                Some(Status::Muted),
            ),
            (
                "muted while talking",
                with(|f| {
                    f.person.muted = true;
                    f.person.talking = true;
                }),
                Some(Status::Muted),
            ),
            (
                "the agent listens and nothing is queued",
                with(|f| f.listening = true),
                Some(Status::GoAhead),
            ),
            (
                "the person talks",
                with(|f| f.person.talking = true),
                Some(Status::Hearing),
            ),
            (
                "the person talks while the agent listens",
                with(|f| {
                    f.person.talking = true;
                    f.listening = true;
                }),
                Some(Status::Hearing),
            ),
            (
                "the person talks over the agent",
                with(|f| {
                    f.person.talking = true;
                    f.work.sounding = true;
                }),
                Some(Status::Hearing),
            ),
        ]);
    }

    #[test]
    fn the_agent_has_the_turn() {
        check(vec![
            (
                "the agent listens but something is under way",
                with(|f| {
                    f.listening = true;
                    f.work.under_way = true;
                }),
                Some(working(Activity::Thinking)),
            ),
            (
                "the agent listens, a drawing is under way",
                with(|f| {
                    f.listening = true;
                    f.work.under_way = true;
                    f.work.drawing = true;
                }),
                Some(working(Activity::Drawing)),
            ),
            (
                "no listen open and nothing runs: thinking, never go ahead",
                READY,
                Some(working(Activity::Thinking)),
            ),
            (
                "a tool reads",
                with(|f| f.tool = Some(Activity::Reading)),
                Some(working(Activity::Reading)),
            ),
            (
                "a tool searches",
                with(|f| f.tool = Some(Activity::Searching)),
                Some(working(Activity::Searching)),
            ),
            (
                "a tool runs",
                with(|f| f.tool = Some(Activity::Running)),
                Some(working(Activity::Running)),
            ),
            (
                "a tool, then the agent listens again",
                with(|f| {
                    f.tool = Some(Activity::Reading);
                    f.listening = true;
                }),
                Some(Status::GoAhead),
            ),
            (
                "a drawing under way beats a tool",
                with(|f| {
                    f.tool = Some(Activity::Reading);
                    f.work.under_way = true;
                    f.work.drawing = true;
                }),
                Some(working(Activity::Drawing)),
            ),
            (
                "the agent's voice",
                with(|f| f.work.sounding = true),
                Some(Status::Talking),
            ),
            (
                "the agent's voice while a listen is open",
                with(|f| {
                    f.work.sounding = true;
                    f.listening = true;
                    f.work.under_way = true;
                }),
                Some(Status::Talking),
            ),
        ]);
    }

    #[test]
    fn every_combination_has_an_answer_and_go_ahead_is_never_early() {
        let tools = [
            None,
            Some(Activity::Reading),
            Some(Activity::Searching),
            Some(Activity::Running),
            Some(Activity::Thinking),
        ];
        for bits in 0_u32..(1 << 12) {
            let bit = |n: u32| bits & (1 << n) != 0;
            for tool in tools {
                let facts = Facts {
                    joined: bit(0),
                    ears: if bit(11) {
                        Ears::Deaf
                    } else if bit(1) {
                        Ears::Gone
                    } else {
                        Ears::Fine
                    },
                    listening: bit(2),
                    ready: Ready {
                        microphone: bit(3),
                        speech: bit(4),
                        agent: bit(5),
                    },
                    person: Person {
                        muted: bit(6),
                        talking: bit(7),
                    },
                    work: Work {
                        sounding: bit(8),
                        under_way: bit(9),
                        drawing: bit(10),
                    },
                    tool,
                };
                let got = status(&facts);
                assert_eq!(got.is_none(), !facts.joined, "{facts:?}");
                if got == Some(Status::GoAhead) {
                    let every = facts.ready.microphone && facts.ready.speech && facts.ready.agent;
                    let idle = !facts.work.under_way
                        && !facts.work.sounding
                        && !facts.person.talking
                        && !facts.person.muted;
                    assert!(
                        every && idle && facts.listening && facts.ears == Ears::Fine,
                        "{facts:?}"
                    );
                }
            }
        }
    }

    const GO: Option<Status> = Some(Status::GoAhead);
    const THINK: Option<Status> = Some(Status::Working {
        what: Activity::Thinking,
    });
    const HEAR: Option<Status> = Some(Status::Hearing);

    #[test]
    fn the_first_status_goes_out_at_once() {
        let mut shown = Shown::default();
        assert_eq!(shown.next(GO, 10), Some((Status::GoAhead, 1)));
        assert_eq!(shown.next(GO, 11), None);
    }

    #[test]
    fn a_status_stays_at_least_400_ms() {
        let mut shown = Shown::default();
        shown.next(GO, 1_000);
        assert_eq!(shown.next(THINK, 1_100), None);
        assert_eq!(shown.next(THINK, 1_399), None);
        assert_eq!(
            shown.next(THINK, 1_400),
            Some((
                Status::Working {
                    what: Activity::Thinking
                },
                1
            ))
        );
    }

    #[test]
    fn a_status_that_was_wanted_and_went_again_is_never_shown() {
        let mut shown = Shown::default();
        shown.next(GO, 1_000);
        assert_eq!(shown.next(THINK, 1_100), None);
        assert_eq!(shown.next(GO, 1_200), None);
        assert_eq!(shown.next(GO, 2_000), None);
    }

    #[test]
    fn talking_comes_and_goes_at_once() {
        let mut shown = Shown::default();
        shown.next(GO, 1_000);
        assert_eq!(shown.next(HEAR, 1_050), Some((Status::Hearing, 1)));
        assert_eq!(
            shown.next(THINK, 1_100),
            Some((
                Status::Working {
                    what: Activity::Thinking
                },
                1
            ))
        );
    }

    #[test]
    fn it_counts_how_often_each_kind_was_shown() {
        let mut shown = Shown::default();
        assert_eq!(shown.next(GO, 0), Some((Status::GoAhead, 1)));
        shown.next(HEAR, 1_000);
        assert_eq!(shown.next(GO, 2_000), Some((Status::GoAhead, 2)));
        shown.forget_page();
        assert_eq!(shown.next(GO, 2_010), Some((Status::GoAhead, 2)));
    }

    #[test]
    fn no_status_before_the_join_clears_what_was_shown() {
        let mut shown = Shown::default();
        shown.next(GO, 0);
        assert_eq!(shown.next(None, 5_000), None);
        assert_eq!(shown.next(GO, 5_001), Some((Status::GoAhead, 2)));
    }
}
