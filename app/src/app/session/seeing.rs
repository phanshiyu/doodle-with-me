//! What the agent sees of the board: `look`, and what the person did, told along with what they
//! said.

use std::collections::VecDeque;

use tokio::sync::oneshot;

use crate::app::turns::Input;
use crate::domain::page::{FromPage, ToPage};
use crate::domain::talk::{Look, Looking, News, Picture};
use crate::scene::{Changes, MOST_LISTED, Mapped, Part, Rect, Snapshot};

use super::{Looked, Outside, PageOut, Session};

/// How long `look` waits for the pen.
const DRAWING_MS: u64 = 10_000;
/// How long the page is given to make a picture.
const PICTURE_MS: u64 = 3_000;
/// The widest or tallest a picture may be.
const MOST_PIXELS: u32 = 1_024;
/// How many tellings can be taken back.
const MOST_GIVEN: usize = 4;
/// How many pictures are remembered, so that none is sent twice.
const MOST_SENT: usize = 6;
/// After this many changes since the agent last had the whole board, it gets it again, in case it
/// has been forgetting.
const MANY_CHANGES: usize = 30;
/// The most things of a board sent unasked.
const MOST_RECAPPED: usize = 60;
/// Where the numbers of the pictures the app asks for on its own begin, clear of the calls'.
const OWN: u64 = 1 << 40;
/// The most names of planned things a look lists.
const MOST_PLANNED: usize = 40;

/// One telling, which might not arrive.
#[derive(Debug)]
struct Given {
    asker: Asker,
    changes: Changes,
    /// The whole board went with it.
    recapped: bool,
    /// The things its map named.
    named: Vec<String>,
    /// The pictures that went with it.
    pictures: Vec<String>,
    taken_back: Vec<String>,
    /// That speech can't hear the person.
    deaf: bool,
}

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
    /// The pictures asked of the page, when they have been.
    asked: Option<Vec<Part>>,
}

#[derive(Debug, Default)]
pub(super) struct Seeing {
    looks: Vec<Waiting>,
    /// Looks the person cut in on, which now wait for what they say.
    cut_looks: Vec<(u64, oneshot::Sender<Looked>)>,
    /// The agent was stopped and hasn't been told.
    untold_cut: bool,
    /// What was told and might not arrive.
    given: VecDeque<Given>,
    /// The agent's memory was cut, so the board goes with the next thing it is told.
    forgotten: bool,
    /// Changes since the agent last had the whole board.
    changes: usize,
    /// The number and the parts of the pictures of the person's change that were asked for last.
    wanted: (u64, Vec<Part>),
    /// The pictures the agent was given lately.
    sent: VecDeque<String>,
    /// How to take back what a `look` marked as seen, by call.
    looked: VecDeque<(u64, Option<Snapshot>, Vec<String>)>,
}

impl Seeing {
    /// The pictures the agent has not been given yet, which it now is.
    fn fresh(&mut self, pictures: &[Picture]) -> Vec<Picture> {
        pictures
            .iter()
            .filter(|picture| {
                let new = !self.sent.contains(&picture.png);
                if new {
                    if self.sent.len() >= MOST_SENT {
                        self.sent.pop_front();
                    }
                    self.sent.push_back(picture.png.clone());
                }
                new
            })
            .cloned()
            .collect()
    }

    pub(super) const fn changed(&mut self, by: usize) {
        self.changes = self.changes.saturating_add(by);
    }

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

    pub(super) fn all_waiting_for_words(&mut self) -> Vec<(u64, oneshot::Sender<Looked>)> {
        std::mem::take(&mut self.cut_looks)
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

/// What the page is asked to draw: nothing named means the whole board.
fn wanted(parts: &[Part]) -> Vec<Vec<String>> {
    parts
        .iter()
        .map(|part| part.only.clone())
        .filter(|only| !only.is_empty())
        .collect()
}

/// The page's pictures with their lines, leaving out any that is no picture.
fn pictured(parts: &[Part], pngs: Vec<String>) -> Vec<Picture> {
    parts
        .iter()
        .zip(pngs)
        .filter(|(_, png)| is_picture(png))
        .map(|(part, png)| Picture {
            line: part.line.clone(),
            png,
        })
        .collect()
}

impl<O: Outside> Session<O> {
    /// What the person did since the agent was last told, for whoever is being told now.
    pub(super) fn news(&mut self, asker: Asker) -> News {
        let told = self.scene.tell();
        let not_drawn = self.scene.taken_back();
        let still_drawing = self.still_drawing(None);
        let they_rearranged = self
            .live
            .as_mut()
            .map(|live| live.heap.take())
            .unwrap_or_default();
        let cells = self.scene.cells_line(&told.changed);
        let Some(live) = &mut self.live else {
            return News::default();
        };
        live.seeing.changed(told.lines.len());
        let deaf = live.unheard.tell(live.lost.is_some());
        let recap = live.seeing.forgotten || live.seeing.changes >= MANY_CHANGES;
        if told.lines.is_empty()
            && not_drawn.is_empty()
            && still_drawing.is_empty()
            && they_rearranged.is_empty()
            && deaf.is_none()
            && !recap
        {
            return News::default();
        }
        let board = recap.then(|| {
            live.seeing.forgotten = false;
            live.seeing.changes = 0;
            // All of it, names too: it goes because they may have been forgotten.
            self.scene.forget_all_names();
            let plans = self.book.plans(&self.scene);
            let mapped = self.scene.map(None, &plans, MOST_RECAPPED);
            self.scene.told_names(&mapped);
            mapped
        });
        let ready = if told.needs_picture {
            self.scene.pictures()
        } else {
            &[]
        };
        let told_deaf = deaf.is_some();
        let note = deaf.or_else(|| {
            (told.needs_picture && ready.is_empty()).then(|| {
                "Words can't say it all; call look with picture true to see it.".to_owned()
            })
        });
        let pictures = live.seeing.fresh(ready);
        if live.seeing.given.len() >= MOST_GIVEN {
            live.seeing.given.pop_front();
        }
        live.seeing.given.push_back(Given {
            asker,
            changes: told.held,
            recapped: recap,
            named: board.as_ref().map_or_else(Vec::new, |m| m.named.clone()),
            pictures: pictures.iter().map(|p| p.png.clone()).collect(),
            taken_back: not_drawn.clone(),
            deaf: told_deaf,
        });
        News {
            on_board: {
                // Where what they touched is now.
                let mut lines = told.lines;
                lines.extend(cells.filter(|_| !lines.is_empty()));
                lines
            },
            pictures,
            note,
            board: board.map(|m| m.text),
            not_drawn,
            still_drawing,
            they_rearranged,
        }
    }

    /// What the person's talking held up and that is being drawn after all, and what this
    /// sentence is about to draw without a word.
    pub(super) fn still_drawing(&self, this: Option<u64>) -> Vec<String> {
        let turns = &self.turns;
        self.scene
            .drawing_names(|n| Some(n) == this || turns.is_held(n) || turns.is_kept(n))
    }

    /// The agent's memory of the call was cut.
    pub(super) fn forgot(&mut self) {
        let Some(live) = &mut self.live else { return };
        live.seeing.forgotten = true;
        live.seeing.sent.clear();
        self.scene.unlook(None);
        self.scene.forget_all_names();
    }

    /// When words will not do for what the person has just done, asks the page for pictures of
    /// those parts, so that they are there when their words are.
    pub(super) fn want_picture(&mut self) {
        let told = self.scene.tell();
        let (needed, changed) = (told.needs_picture, told.changed);
        self.scene.untell(told.held);
        if !needed {
            return;
        }
        let parts = self.scene.parts(&changed);
        let Some(live) = &mut self.live else { return };
        if parts.is_empty() {
            return;
        }
        let id = live.seeing.wanted.0.max(OWN).saturating_add(1);
        let asked = wanted(&parts);
        live.seeing.wanted = (id, parts);
        live.send(PageOut::Message(ToPage::Look { id, parts: asked }));
    }

    /// The telling never arrived.
    pub(super) fn untell(&mut self, asker: Asker) {
        let Some(live) = &mut self.live else { return };
        let Some(at) = live.seeing.given.iter().position(|g| g.asker == asker) else {
            return;
        };
        if let Some(given) = live.seeing.given.remove(at) {
            live.seeing.forgotten |= given.recapped;
            live.unheard.told &= !given.deaf;
            // A picture that never arrived has not been sent.
            live.seeing.sent.retain(|png| !given.pictures.contains(png));
            self.scene.untell(given.changes);
            self.scene.forget_names(&given.named);
            self.scene.still_taken_back(given.taken_back);
        }
    }

    pub(super) fn told_for_good(&mut self, asker: Asker) {
        if let Some(live) = &mut self.live {
            live.seeing.given.retain(|g| g.asker != asker);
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
        live.agent_is_here();
        if live.seeing.untold_cut {
            // They cut in and the agent hasn't heard it yet: that comes first.
            live.seeing.cut_looks.push((call, reply));
            self.turn(Input::Listen {
                call,
                for_look: true,
            });
            return;
        }
        live.seeing.looks.push(Waiting {
            call,
            what,
            reply,
            until_ms: now.saturating_add(DRAWING_MS),
            asked: None,
        });
    }

    /// The pictures a look should be given: of a thing, of what changed, or of everything.
    fn parts_for(&mut self, what: &Looking) -> Vec<Part> {
        let near = self.looked_at(what.at.as_deref()).unwrap_or_default();
        if what.since_last && near.is_empty() {
            // Only worked out here: it counts as seen when the answer goes.
            let since = self.scene.since_last_look();
            self.scene.unlook(since.before);
            return self.scene.parts(&since.changed);
        }
        vec![Part {
            only: near,
            line: what.at.as_ref().map_or_else(
                || "The whole board.".to_owned(),
                |at| {
                    let name = self
                        .scene
                        .lettered(at)
                        .map_or_else(|| at.clone(), |t| t.name);
                    format!("Close up on \"{name}\".")
                },
            ),
        }]
    }

    /// The things a look is of: a whole diagram, or a thing with its neighbours. `None` for
    /// everything, which is also what a name of nothing gets.
    fn looked_at(&self, at: Option<&str>) -> Option<Vec<String>> {
        let at = at?;
        let diagram = self.book.get(at).and_then(|d| self.book.diagrams.get(d));
        let ids = diagram.map_or_else(
            || self.scene.near(at),
            |diagram| {
                diagram
                    .pieces
                    .iter()
                    .filter_map(|p| diagram.shape(&p.key).map(str::to_owned))
                    .collect()
            },
        );
        (diagram.is_some() || !ids.is_empty()).then_some(ids)
    }

    fn mapped(&self, at: Option<&str>) -> Mapped {
        let only = self.looked_at(at);
        let plans = self.book.plans(&self.scene);
        self.scene.map(only.as_deref(), &plans, MOST_LISTED)
    }

    /// What a look says of the plans: what isn't shown, what has changed since, and on request
    /// a diagram in the plan language.
    fn plans(&self, what: &Looking) -> (Vec<String>, Option<String>) {
        let asked = what
            .at
            .as_deref()
            .and_then(|name| self.book.get(name))
            .and_then(|d| self.book.diagrams.get(d));
        let mut notes = Vec::new();
        let diagrams: Vec<_> =
            asked.map_or_else(|| self.book.diagrams.iter().collect(), |d| vec![d]);
        for diagram in diagrams {
            let listed = |names: Vec<String>| {
                let more = names.len().saturating_sub(MOST_PLANNED);
                let mut text = names
                    .into_iter()
                    .take(MOST_PLANNED)
                    .collect::<Vec<_>>()
                    .join(", ");
                if more > 0 {
                    text = format!("{text} and {more} more");
                }
                text
            };
            let hidden = diagram.hidden(&self.scene);
            if !hidden.is_empty() {
                notes.push(format!(
                    "Not shown yet in \"{}\": {}.",
                    diagram.name,
                    listed(hidden)
                ));
            }
            let stale = diagram.stale(&self.scene);
            if !stale.is_empty() {
                notes.push(format!(
                    "\"{}\" plans these differently from how they are drawn: {}. Use show or move.",
                    diagram.name,
                    listed(stale)
                ));
            }
        }
        let text = what
            .also
            .text
            .then(|| asked.or_else(|| self.book.current()))
            .flatten()
            .map(|d| d.text(&self.scene));
        (notes, text)
    }

    /// Answers one look, and counts what it showed as seen only if the answer goes.
    fn answer(&mut self, look: Waiting, pictures: Vec<Picture>, note: Option<&str>) {
        let what = &look.what;
        self.scene.ask_not_there(what.also.not_there);
        let mapped = self.mapped(what.at.as_deref());
        self.scene.ask_not_there(false);
        let (planned, text) = self.plans(what);
        let unknown = what
            .at
            .as_deref()
            .filter(|at| self.looked_at(Some(at)).is_none())
            .map(|name| format!("There is nothing called \"{name}\", so this is the whole board."));
        let since = self.scene.since_last_look();
        let undrawn = self.scene.undrawn();
        let still = (!undrawn.is_empty()).then(|| {
            format!(
                "Still being drawn, so not on the map yet: {}. Look again in a moment.",
                undrawn.join(", ")
            )
        });
        let notes: Vec<String> = [note.map(str::to_owned), unknown, still]
            .into_iter()
            .flatten()
            .chain(planned)
            .collect();
        let found = Look {
            map: mapped.text.clone(),
            changed: what.since_last.then_some(since.lines),
            pictures,
            note: (!notes.is_empty()).then(|| notes.join(" ")),
            text,
        };
        if look.reply.send(Looked::Saw(found)).is_err() {
            self.scene.unlook(since.before);
        } else if let Some(live) = &mut self.live {
            self.scene.told_names(&mapped);
            self.scene.told_missing(&mapped);
            // Only a map that names all it shows stands in for the whole board.
            if mapped.complete {
                live.seeing.changes = 0;
            }
            if live.seeing.looked.len() >= MOST_GIVEN {
                live.seeing.looked.pop_front();
            }
            live.seeing
                .looked
                .push_back((look.call, since.before, mapped.named));
        }
    }

    /// The agent gave up on a `look` whose answer had already left.
    pub(super) fn unsee(&mut self, call: u64) {
        let Some(live) = &mut self.live else { return };
        let Some(at) = live.seeing.looked.iter().position(|(c, ..)| *c == call) else {
            return;
        };
        if let Some((_, before, named)) = live.seeing.looked.remove(at) {
            self.scene.unlook(before);
            self.scene.forget_names(&named);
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
                self.turn(Input::Listen {
                    call,
                    for_look: true,
                });
            }
            return;
        }
        let joined = live.has_board();
        let mut waiting = Vec::new();
        for mut look in std::mem::take(&mut live.seeing.looks) {
            let late = now >= look.until_ms;
            if look.asked.is_some() {
                if late || !joined {
                    let note = "The picture didn't come in time, so this is the list alone.";
                    self.answer(look, Vec::new(), Some(note));
                    continue;
                }
            } else if !drawing || late || !joined {
                let parts = if look.what.picture && joined {
                    self.parts_for(&look.what)
                } else {
                    Vec::new()
                };
                if parts.is_empty() {
                    let note = if joined {
                        look.what
                            .picture
                            .then_some("Nothing has changed that a picture could show.")
                    } else {
                        Some("Nobody is on the board, so this is how it was left.")
                    };
                    self.answer(look, Vec::new(), note);
                    continue;
                }
                if let Some(live) = &mut self.live {
                    live.send(PageOut::Message(ToPage::Look {
                        id: look.call,
                        parts: wanted(&parts),
                    }));
                }
                look.asked = Some(parts);
                look.until_ms = now.saturating_add(PICTURE_MS);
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
            FromPage::ImageLost { .. } => self.scene.image_lost(),
            FromPage::Picture { id, pngs } if id > OWN => {
                // Ones asked for before their latest change show an older board.
                let Some(live) = &self.live else { return };
                if live.seeing.wanted.0 == id {
                    let pictures = pictured(&live.seeing.wanted.1, pngs);
                    self.scene.set_pictures(pictures);
                }
            }
            FromPage::Picture { id, pngs } => {
                let Some(live) = &mut self.live else { return };
                let Some(at) = live
                    .seeing
                    .looks
                    .iter()
                    .position(|look| look.asked.is_some() && look.call == id)
                else {
                    return;
                };
                let look = live.seeing.looks.remove(at);
                let made = pictured(look.asked.as_deref().unwrap_or_default(), pngs);
                // Asked for, so sent even if it is one the agent had: it may have forgotten.
                // Remembered, so that it isn't sent again unasked.
                live.seeing.fresh(&made);
                let note = made
                    .is_empty()
                    .then_some("The page couldn't make a picture, so this is the list alone.");
                self.answer(look, made, note);
            }
            _ => {}
        }
    }
}
