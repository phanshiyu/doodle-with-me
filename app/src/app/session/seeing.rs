//! What the agent sees of the board: `look`, and what the person did, told along with what they
//! said.

use std::collections::VecDeque;

use tokio::sync::oneshot;

use crate::app::turns::Input;
use crate::domain::page::{FromPage, ToPage};
use crate::domain::talk::{Look, Looking, News};
use crate::scene::{Changes, Rect};

use super::{Looked, Outside, PageOut, Session};

/// How long `look` waits for the pen.
const DRAWING_MS: u64 = 10_000;
/// How long the page is given to make a picture.
const PICTURE_MS: u64 = 3_000;
/// The widest or tallest a picture may be.
const MOST_PIXELS: u32 = 1_024;
/// How many tellings can be taken back.
const MOST_GIVEN: usize = 4;

/// Who was told what the person did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Asker {
    Call(u64),
    Hook(u64),
}

/// A `look` that hasn't been answered.
#[derive(Debug)]
struct Waiting {
    call: u64,
    what: Looking,
    reply: oneshot::Sender<Looked>,
    /// When to stop waiting for the pen, or for the picture once it is asked for.
    until_ms: u64,
    asked: bool,
}

#[derive(Debug, Default)]
pub(super) struct Seeing {
    looks: Vec<Waiting>,
    /// Looks the person cut in on, which now wait for what they say.
    cut_looks: Vec<(u64, oneshot::Sender<Looked>)>,
    /// The agent was stopped and hasn't been told.
    untold_cut: bool,
    /// What was told and might not arrive.
    given: VecDeque<(Asker, Changes)>,
}

impl Seeing {
    pub(super) const fn cut(&mut self) {
        self.untold_cut = true;
    }

    pub(super) const fn told(&mut self) {
        self.untold_cut = false;
    }

    pub(super) fn cancel(&mut self, call: u64) {
        self.looks.retain(|look| look.call != call);
        self.cut_looks.retain(|(waiting, _)| *waiting != call);
    }

    pub(super) fn waiting_for_words(&mut self, call: u64) -> Option<oneshot::Sender<Looked>> {
        let at = self.cut_looks.iter().position(|(c, _)| *c == call)?;
        Some(self.cut_looks.remove(at).1)
    }

    pub(super) fn end(&mut self) {
        for look in self.looks.drain(..) {
            look.reply.send(Looked::Ended).ok();
        }
        for (_, reply) in self.cut_looks.drain(..) {
            reply.send(Looked::Ended).ok();
        }
    }
}

/// The value of a base64 letter.
fn sextet(letter: u8) -> Option<u32> {
    let value = match letter {
        b'A'..=b'Z' => letter.checked_sub(b'A')?,
        b'a'..=b'z' => letter.checked_sub(b'a')?.checked_add(26)?,
        b'0'..=b'9' => letter.checked_sub(b'0')?.checked_add(52)?,
        b'+' => 62,
        b'/' => 63,
        _ => return None,
    };
    Some(u32::from(value))
}

/// Whether this is a PNG in base64, no larger than a picture of the board should be.
pub(super) fn is_picture(png: &str) -> bool {
    let body = png.trim_end_matches('=');
    if !png.len().is_multiple_of(4)
        || png.len().saturating_sub(body.len()) > 2
        || !body.bytes().all(|b| sextet(b).is_some())
    {
        return false;
    }
    // The first 24 bytes: the signature, then the header with the width and the height.
    let Some(start) = png.get(..32) else {
        return false;
    };
    let bytes: Vec<u8> = start
        .as_bytes()
        .chunks(4)
        .flat_map(|group| {
            let bits = group
                .iter()
                .filter_map(|b| sextet(*b))
                .fold(0_u32, |all, six| all << 6 | six);
            bits.to_be_bytes().into_iter().skip(1)
        })
        .collect();
    let number = |at: usize| {
        bytes
            .get(at..at.saturating_add(4))
            .and_then(|four| four.try_into().ok())
            .map_or(u32::MAX, u32::from_be_bytes)
    };
    let fits = |size: u32| (1..=MOST_PIXELS).contains(&size);
    bytes.starts_with(b"\x89PNG\r\n\x1a\n") && fits(number(16)) && fits(number(20))
}

impl<O: Outside> Session<O> {
    /// What the person did since the agent was last told, for whoever is being told now.
    pub(super) fn news(&mut self, asker: Asker) -> News {
        let told = self.scene.tell();
        let Some(live) = &mut self.live else {
            return News::default();
        };
        if told.lines.is_empty() {
            return News::default();
        }
        if live.seeing.given.len() >= MOST_GIVEN {
            live.seeing.given.pop_front();
        }
        live.seeing.given.push_back((asker, told.held));
        let picture = told
            .needs_picture
            .then(|| self.scene.picture().map(str::to_owned))
            .flatten();
        let note = (told.needs_picture && picture.is_none())
            .then(|| "Words can't say it all; call look with picture true to see it.".to_owned());
        News {
            on_board: told.lines,
            picture,
            note,
        }
    }

    /// The telling never arrived.
    pub(super) fn untell(&mut self, asker: Asker) {
        let Some(live) = &mut self.live else { return };
        let Some(at) = live.seeing.given.iter().position(|(a, _)| *a == asker) else {
            return;
        };
        if let Some((_, held)) = live.seeing.given.remove(at) {
            self.scene.untell(held);
        }
    }

    pub(super) fn told_for_good(&mut self, asker: Asker) {
        if let Some(live) = &mut self.live {
            live.seeing.given.retain(|(a, _)| *a != asker);
        }
    }

    pub(super) fn look(&mut self, call: u64, what: Looking, reply: oneshot::Sender<Looked>) {
        let now = self.now_ms();
        let ended = self.ended;
        let Some(live) = &mut self.live else {
            let answer = if ended {
                Looked::Ended
            } else {
                Looked::Refused("no call is open; call start first".to_owned())
            };
            reply.send(answer).ok();
            return;
        };
        if live.seeing.untold_cut {
            // They cut in and the agent hasn't heard it yet: that comes first.
            live.seeing.cut_looks.push((call, reply));
            self.turn(Input::Listen { call });
            return;
        }
        live.seeing.looks.push(Waiting {
            call,
            what,
            reply,
            until_ms: now.saturating_add(DRAWING_MS),
            asked: false,
        });
    }

    /// What a look finds, and which things to draw in a close-up.
    fn see(&mut self, what: &Looking, picture: Option<String>, note: Option<&str>) -> Look {
        let (things, problems, only) = self.scene.look(what.at.as_deref());
        let unknown =
            what.at.as_ref().filter(|_| only.is_empty()).map(|name| {
                format!("There is nothing called \"{name}\", so this is the whole board.")
            });
        let changed = self.scene.since_last_look();
        Look {
            things,
            problems,
            changed: what.since_last.then_some(changed),
            picture,
            note: note.map(str::to_owned).or(unknown),
        }
    }

    /// Answers each `look` whose wait is over.
    pub(super) fn answer_looks(&mut self) {
        let now = self.now_ms();
        let drawing = self.scene.drawing();
        let Some(live) = &mut self.live else { return };
        if live.seeing.looks.is_empty() {
            return;
        }
        if live.seeing.untold_cut {
            let looks = std::mem::take(&mut live.seeing.looks);
            let calls: Vec<u64> = looks.iter().map(|look| look.call).collect();
            live.seeing
                .cut_looks
                .extend(looks.into_iter().map(|look| (look.call, look.reply)));
            for call in calls {
                self.turn(Input::Listen { call });
            }
            return;
        }
        let joined = live.has_board();
        let mut waiting = Vec::new();
        for mut look in std::mem::take(&mut live.seeing.looks) {
            let late = now >= look.until_ms;
            if look.asked {
                if late || !joined {
                    let note = "The picture didn't come in time, so this is the list alone.";
                    let seen = self.see(&look.what, None, Some(note));
                    look.reply.send(Looked::Saw(seen)).ok();
                    continue;
                }
            } else if !drawing || late || !joined {
                if look.what.picture && joined {
                    let (_, _, only) = self.scene.look(look.what.at.as_deref());
                    if let Some(live) = &mut self.live {
                        live.send(PageOut::Message(ToPage::Look {
                            id: look.call,
                            only,
                        }));
                    }
                    look.asked = true;
                    look.until_ms = now.saturating_add(PICTURE_MS);
                } else {
                    let note = if joined {
                        drawing.then_some("Some of it is still being drawn.")
                    } else {
                        Some("Nobody is on the board, so this is how it was left.")
                    };
                    let seen = self.see(&look.what, None, note);
                    look.reply.send(Looked::Saw(seen)).ok();
                    continue;
                }
            }
            waiting.push(look);
        }
        if let Some(live) = &mut self.live {
            live.seeing.looks = waiting;
        }
    }

    /// What the page says about how the board looks.
    pub(super) fn page_shows(&mut self, message: FromPage) {
        match message {
            FromPage::View {
                x,
                y,
                width,
                height,
            } => self.scene.set_view(Rect::new(
                f64::from(x),
                f64::from(y),
                f64::from(width),
                f64::from(height),
            )),
            FromPage::Image { id, data } => {
                if self.scene.image(id.clone(), data.clone()) {
                    if let Some(live) = &mut self.live {
                        live.call.journal.image(&id, &data);
                    }
                } else {
                    tracing::warn!(bytes = data.len(), "an image was not kept");
                }
            }
            FromPage::Picture { id: None, png } => {
                self.scene.set_picture(is_picture(&png).then_some(png));
            }
            FromPage::Picture {
                id: Some(id), png, ..
            } => {
                let Some(live) = &mut self.live else { return };
                let Some(at) = live
                    .seeing
                    .looks
                    .iter()
                    .position(|look| look.asked && look.call == id)
                else {
                    return;
                };
                let look = live.seeing.looks.remove(at);
                let good = is_picture(&png);
                let note = (!good)
                    .then_some("The page couldn't make a picture, so this is the list alone.");
                let seen = self.see(&look.what, good.then_some(png), note);
                look.reply.send(Looked::Saw(seen)).ok();
            }
            _ => {}
        }
    }
}
