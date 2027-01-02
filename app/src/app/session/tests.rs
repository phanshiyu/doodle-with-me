//! A letter may stand for a name only once the name has arrived. These are the answers that don't.

use tokio::sync::{mpsc, oneshot};

use super::{Call, Handle, Looked, Outside, PageOut, run};
use crate::domain::page::{FromPage, Shape, Who};
use crate::domain::ports::{Journal, Later, Running, Speech};
use crate::domain::talk::Looking;
use crate::scene::fake_page::element;

struct Nothing;

impl Speech for Nothing {
    fn speak(&mut self, _: u64, _: &str) {}
    fn cancel(&mut self, _: u64) {}
    fn taken(&mut self, _: u64) {}
    fn microphone(&mut self, _: Vec<i16>) {}
    fn close(self: Box<Self>) -> Later<'static> {
        Box::pin(async {})
    }
}

impl Journal for Nothing {
    fn words(&mut self, _: Who, _: &str) {}
    fn board(&mut self, _: &[Shape]) {}
    fn image(&mut self, _: &str, _: &str) {}
    fn trouble(&self) -> Option<String> {
        None
    }
}

impl Running for Nothing {
    fn close(self: Box<Self>) -> Later<'static> {
        Box::pin(async {})
    }
}

impl Outside for Nothing {
    fn open(&mut self, _: Handle) -> Result<Call, String> {
        Ok(Call {
            speech: Box::new(Self),
            journal: Box::new(Self),
            page: Box::new(Self),
            hooks: Box::new(Self),
            link: String::new(),
            opened: false,
        })
    }
}

/// A call with one box of theirs on its board.
async fn with_a_box() -> (Handle, mpsc::Receiver<PageOut>) {
    let (session, _) = run(Nothing);
    session.start().await.await.ok();
    let (page, out) = mpsc::channel(64);
    session.page_connected(1, page).await;
    let made = element(serde_json::json!({
        "id": "p", "type": "rectangle", "version": 1,
        "x": 300, "y": 260, "width": 180, "height": 90,
    }));
    let changed = made.into_iter().collect();
    let shapes = FromPage::Shapes {
        changed,
        removed: Vec::new(),
    };
    session.page_message(1, shapes).await;
    (session, out)
}

async fn look(session: &Handle, call: u64) -> String {
    match session.look(call, Looking::default()).await.await {
        Ok(Looked::Saw(found)) => found.map,
        other => format!("{other:?}"),
    }
}

const NAMED: &str = "a box 1\ntheirs: a\n  A\n1 a\noff: nothing";
const KNOWN: &str = "  A\n1 a\noff: nothing";

#[tokio::test]
async fn an_answer_nobody_took_names_nothing() {
    let (session, _page) = with_a_box().await;
    let gone: oneshot::Receiver<Looked> = session.look(1, Looking::default()).await;
    drop(gone);
    assert_eq!(look(&session, 2).await, NAMED);
    assert_eq!(look(&session, 3).await, KNOWN);
}

#[tokio::test]
async fn an_answer_given_up_on_is_taken_back() {
    let (session, _page) = with_a_box().await;
    assert_eq!(look(&session, 1).await, NAMED);
    session.cancel(1).await;
    assert_eq!(look(&session, 2).await, NAMED);
}

#[tokio::test]
async fn a_cut_memory_brings_the_names_again() {
    let (session, _page) = with_a_box().await;
    assert_eq!(look(&session, 1).await, NAMED);
    assert_eq!(look(&session, 2).await, KNOWN);
    session.forgot().await;
    assert_eq!(look(&session, 3).await, NAMED);
}

mod drawing;

mod unheard {
    use super::super::live::Unheard;

    /// Half a second of loud sound, told every half second from `from_ms` on.
    fn noise(unheard: &mut Unheard, from_ms: u64, times: u64) -> bool {
        let mut now_ms = from_ms;
        let mut said = false;
        for _ in 0..times {
            said |= unheard.add(500, now_ms);
            now_ms = now_ms.saturating_add(500);
        }
        said
    }

    #[test]
    fn the_agent_is_told_once_for_the_call() {
        let mut unheard = Unheard::default();
        assert!(!noise(&mut unheard, 1_000, 5));
        assert_eq!(unheard.tell(false), None);
        assert!(noise(&mut unheard, 3_500, 1));
        assert!(unheard.tell(false).is_some());
        assert_eq!(unheard.tell(false), None);
        // A new speech process, and it goes on: it is the same call.
        unheard.clear();
        assert!(noise(&mut unheard, 4_000, 6));
        assert_eq!(unheard.tell(false), None);
    }

    #[test]
    fn single_noises_never_add_up() {
        let mut unheard = Unheard::default();
        for now_ms in (4_000..200_000).step_by(4_000) {
            assert!(!unheard.add(500, now_ms));
        }
        assert!(!unheard.silent);
    }

    #[test]
    fn noise_in_a_call_that_worked_takes_longer_and_is_not_told() {
        let mut unheard = Unheard::default();
        unheard.hear();
        assert!(!noise(&mut unheard, 1_000, 19));
        assert!(noise(&mut unheard, 10_500, 1));
        assert_eq!(unheard.tell(false), None);
        assert!(unheard.tell(true).is_some());
    }

    #[test]
    fn it_is_over_when_the_sound_is() {
        let mut unheard = Unheard::default();
        assert!(noise(&mut unheard, 1_000, 6));
        unheard.fade(13_000);
        assert!(unheard.silent);
        unheard.fade(14_000);
        assert!(!unheard.silent);
    }

    #[test]
    fn what_it_says_depends_on_why() {
        let words = |gone| {
            let mut unheard = Unheard::default();
            noise(&mut unheard, 1_000, 6);
            unheard.tell(gone).unwrap_or_default()
        };
        assert!(words(true).contains("stopped"));
        assert!(words(false).contains("hears no words"));
    }
}
