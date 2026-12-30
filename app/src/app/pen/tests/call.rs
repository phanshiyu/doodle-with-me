//! The steps of a real call, with other words: lists round a small left-to-right plan, a plan
//! that grows a storage, cut-offs that leave planned moves undone, and a plan that changes again.
//! Each step is checked for faults the agent's own drawing would cause.

use super::*;
use crate::domain::talk::Planning;
use crate::scene::{Point, check};

/// A board, its plans and a sentence counter, as one call has them.
struct Call {
    scene: Scene,
    book: Book,
    ids: Box<dyn FnMut() -> String>,
    sentence: u64,
}

impl Call {
    fn new() -> Self {
        Self {
            scene: Scene::default(),
            book: Book::default(),
            ids: Box::new(numbered()),
            sentence: 0,
        }
    }

    /// A sentence with these wants, drawn by the page at once. Says what it noted.
    fn say(&mut self, text: &str, wants: &[Want]) -> Vec<String> {
        self.sentence = self.sentence.saturating_add(1);
        let (_, notes) = place(
            &mut self.scene,
            &mut self.book,
            self.sentence,
            text,
            wants,
            &mut self.ids,
        );
        fake_page::draw(&mut self.scene);
        notes
    }

    /// A sentence the person cut off: its strokes never reach the board.
    fn cut_off(&mut self, text: &str, wants: &[Want]) {
        self.sentence = self.sentence.saturating_add(1);
        let sentence = self.sentence;
        place(
            &mut self.scene,
            &mut self.book,
            sentence,
            text,
            wants,
            &mut self.ids,
        );
        self.scene.drop_unfinished(|n| n == sentence);
    }

    fn plan(&mut self, name: &str, text: &str, below: Option<&str>) -> crate::domain::talk::Stock {
        self.planning(name, text, below, false)
    }

    /// A plan whose glide the person cuts off, so what is on the board stays where it was.
    fn plan_cut_off(&mut self, name: &str, text: &str) -> crate::domain::talk::Stock {
        self.planning(name, text, None, true)
    }

    fn planning(
        &mut self,
        name: &str,
        text: &str,
        below: Option<&str>,
        cut: bool,
    ) -> crate::domain::talk::Stock {
        let planning = Planning {
            reasons: Vec::new(),
            new_diagram_because: None,
            name: name.to_owned(),
            text: text.to_owned(),
            title: None,
            place: below.map(|of| Place {
                side: Side::Below,
                of: of.to_owned(),
            }),
        };
        let stock = self.book.plan(&self.scene, &planning);
        assert!(stock.is_ok(), "the plan was refused: {stock:?}");
        let stock = stock.unwrap_or_default();
        // What the app does at once: the pen takes what is on the board to its new places.
        let target = self
            .book
            .get(name)
            .and_then(|d| self.book.diagrams.get(d))
            .and_then(|d| d.to_glide(&self.scene, stock.relaid));
        if let Some(target) = target {
            let glide = want(Wanted::Move {
                target,
                place: None,
                diagram: Some(name.to_owned()),
            });
            if cut {
                self.cut_off("", &[glide]);
            } else {
                self.say("", &[glide]);
            }
        }
        stock
    }

    fn show(&mut self, text: &str, names: &[&str]) -> Vec<String> {
        let wants: Vec<Want> = names
            .iter()
            .map(|n| {
                want(Wanted::Show {
                    target: (*n).to_owned(),
                    diagram: None,
                })
            })
            .collect();
        self.say(text, &wants)
    }

    /// Arrows whose ends are not on the things they are tied to, and arrows lying along one
    /// another, by what is on the board.
    fn crooked(&self) -> Vec<String> {
        let things = self.scene.things();
        let touching = |point: Option<&Point>, id: &Option<String>| {
            let end = id
                .as_ref()
                .and_then(|id| things.iter().find(|t| t.id == *id));
            point
                .zip(end)
                .is_some_and(|(p, t)| t.rect.grown(14.0).holds(*p))
        };
        let mut found = Vec::new();
        for arrow in things.iter().filter(|t| t.mine && t.kind.joins()) {
            let [from, to] = &arrow.ends;
            if !touching(arrow.path.first(), from) || !touching(arrow.path.last(), to) {
                found.push(format!(
                    "{} does not run between its ends: it goes from {:?} to {:?}, and they are at {:?} and {:?}",
                    arrow.name,
                    arrow.path.first(),
                    arrow.path.last(),
                    from.as_ref().and_then(|id| things.iter().find(|t| t.id == *id)).map(|t| t.rect),
                    to.as_ref().and_then(|id| things.iter().find(|t| t.id == *id)).map(|t| t.rect),
                ));
            }
        }
        found
    }

    /// What lies on what, and arrows with words on things, among the agent's own things.
    fn faults(&self) -> Vec<String> {
        check(&self.scene.things(), None, &[])
            .into_iter()
            .filter(|f| {
                matches!(
                    f.problem.rule,
                    "overlap" | "through" | "words" | "loose_end"
                )
            })
            .map(|f| f.problem.what)
            .collect()
    }
}

const FIRST_PLAN: &str = "flowchart LR\n\
U@{ shape: person, label: \"Sender\" }\n\
S[Relay]\n\
D[(Archive)]\n\
U -->|photo + note| S\n\
S -->|keeps them| D";

const WITH_STORE: &str = "flowchart LR\n\
U@{ shape: person, label: \"Sender\" }\n\
S[Relay]\n\
D[(Archive)]\n\
B@{ shape: storage, label: \"Photo store<br/>S3\" }\n\
U -->|photo + note| S\n\
S -->|note + photo key| D\n\
S -->|photo bytes| B";

const CHANGED: &str = "flowchart LR\n\
U@{ shape: person, label: \"Sender\" }\n\
S[Relay]\n\
D[(Archive)]\n\
B@{ shape: storage, label: \"Photo store<br/>S3\" }\n\
U <-->|caption, upload pass| S\n\
S -->|note + photo key| D\n\
U -->|photo bytes| B";

fn lists(call: &mut Call) {
    call.say(
        "Here is what it does.",
        &[list(
            "What it does",
            &["Send a message", "Read a message"],
            Some((Side::At, "A1")),
        )],
    );
    call.say(
        "Later we add more.",
        &[list(
            "Later",
            &["Search", "Groups", "Calls"],
            Some((Side::RightOf, "What it does")),
        )],
    );
    call.say(
        "Now the size.",
        &[list(
            "Load, per day",
            &["80M people x 6 = 480M messages"],
            Some((Side::RightOf, "Later")),
        )],
    );
    call.say(
        "And more of it.",
        &[
            change("Load, per day", Edit::Add("2M photos".to_owned())),
            change(
                "Load, per day",
                Edit::Add("240 messages per photo".to_owned()),
            ),
        ],
    );
}

/// The call up to the first plan, shown, with a list under the plan.
fn first_part(call: &mut Call) {
    lists(call);
    call.plan("Send", FIRST_PLAN, Some("What it does"));
    call.show(
        "A sender writes to the relay.",
        &["Sender", "Relay", "Sender -> Relay"],
    );
    call.show("The relay keeps them.", &["Archive", "Relay -> Archive"]);
    call.say(
        "The archive breaks first, and then the relay.",
        &[
            want(Wanted::Recolour {
                target: "Archive".to_owned(),
                colour: Colour::Red,
            }),
            want(Wanted::Recolour {
                target: "Relay".to_owned(),
                colour: Colour::Red,
            }),
        ],
    );
    call.say(
        "Here is what breaks.",
        &[list(
            "What breaks",
            &[
                "Archive: fills forty disks every week",
                "Relay: gets 8 times what its one card can carry",
                "Sender: waits for minutes, one hiccup loses all",
            ],
            Some((Side::Below, "Sender")),
        )],
    );
}

#[test]
fn a_plan_that_grows_a_storage_leaves_nothing_on_anything() {
    let mut call = Call::new();
    first_part(&mut call);
    assert_eq!(call.faults(), Vec::<String>::new(), "before the re-plan");
    let stock = call.plan_cut_off("Send", WITH_STORE);
    // Cut-offs: the shows and the planned moves never reach the board, and a ring is dropped.
    call.cut_off(
        "The photo goes to the store.",
        &[want(Wanted::Show {
            target: "Photo store".to_owned(),
            diagram: None,
        })],
    );
    call.cut_off(
        "The archive keeps the key.",
        &[want(Wanted::Move {
            target: "Archive".to_owned(),
            place: None,
            diagram: None,
        })],
    );
    call.cut_off("Note the numbers.", &[ring(&["Load, per day"])]);
    call.show(
        "Here is the store.",
        &["Photo store", "Relay -> Photo store"],
    );
    assert_eq!(
        call.faults(),
        Vec::<String>::new(),
        "after the storage: {:?}",
        stock.problems
    );
}

#[test]
fn a_plan_that_changes_again_keeps_its_arrows_between_their_ends() {
    let mut call = Call::new();
    first_part(&mut call);
    call.plan("Send", WITH_STORE, None);
    call.show(
        "Here is the store.",
        &["Photo store", "Relay -> Photo store"],
    );
    let stock = call.plan("Send", CHANGED, None);
    assert_eq!(
        call.faults(),
        Vec::<String>::new(),
        "after the second plan: {:?}",
        stock.problems
    );
    let notes = call.show(
        "The sender sends the photo itself.",
        &["Sender -> Photo store"],
    );
    assert_eq!(call.faults(), Vec::<String>::new(), "{notes:?}");
    // One arrow between two things.
    let things = call.scene.things();
    let ends = |t: &Thing| t.ends.clone();
    let mut pairs: Vec<_> = things.iter().filter(|t| t.kind.joins()).map(ends).collect();
    let before = pairs.len();
    pairs.sort();
    pairs.dedup();
    assert_eq!(pairs.len(), before, "two arrows join the same two things");
}

#[test]
fn an_arrow_shown_after_a_cut_off_plan_runs_between_where_its_ends_are() {
    let mut call = Call::new();
    first_part(&mut call);
    call.plan("Send", WITH_STORE, None);
    call.show(
        "Here is the store.",
        &["Photo store", "Relay -> Photo store"],
    );
    // The plan changes and the person cuts off the glide: the board keeps the old places.
    call.plan_cut_off("Send", CHANGED);
    call.show(
        "The sender sends the photo itself.",
        &["Sender -> Photo store"],
    );
    assert_eq!(call.crooked(), Vec::<String>::new());
    assert_eq!(call.faults(), Vec::<String>::new());
}

#[test]
fn a_cut_off_repair_does_not_put_the_store_back_on_the_relay() {
    let mut call = Call::new();
    first_part(&mut call);
    call.plan("Send", WITH_STORE, None);
    call.show(
        "Here is the store.",
        &["Photo store", "Relay -> Photo store"],
    );
    call.plan("Send", CHANGED, None);
    // The repair the agent asks for, and the person talks before it is drawn.
    let repair = want(Wanted::Move {
        target: "Photo store".to_owned(),
        place: Some(Place {
            side: Side::At,
            of: "C3".to_owned(),
        }),
        diagram: None,
    });
    let lying = call.faults();
    call.cut_off("The store goes up and to the right.", &[repair]);
    let after = call.faults();
    assert!(
        after.len() <= lying.len(),
        "the cut-off put it back: {lying:?} then {after:?}"
    );
    assert_eq!(after, Vec::<String>::new(), "the board is still not right");
}

#[test]
fn one_plan_arrow_and_one_drawn_by_hand_are_one_arrow() {
    let mut call = Call::new();
    first_part(&mut call);
    call.plan("Send", WITH_STORE, None);
    call.show(
        "Here is the store.",
        &["Photo store", "Relay -> Photo store"],
    );
    call.plan("Send", CHANGED, None);
    call.show(
        "The sender sends the photo itself.",
        &["Sender -> Photo store"],
    );
    call.say(
        "That arrow was wrong.",
        &[arrow("Sender", "Photo store", "photo bytes")],
    );
    let found = call.scene.things();
    let id_of = |name: &str| found.iter().find(|t| t.name == name).map(|t| t.id.clone());
    let (sender, store) = (id_of("Sender"), id_of("Photo store"));
    let joining: Vec<String> = found
        .iter()
        .filter(|t| t.kind.joins())
        .filter(|t| {
            let [from, to] = &t.ends;
            (from == &sender && to == &store) || (from == &store && to == &sender)
        })
        .map(|t| t.name.clone())
        .collect();
    assert_eq!(
        joining.len(),
        1,
        "two arrows between the same two things: {joining:?}"
    );
}
