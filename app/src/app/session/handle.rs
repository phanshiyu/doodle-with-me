//! The way in to the session, shared by the agent, the page, the hook's door and speech.

use std::sync::Arc;

use tokio::sync::{mpsc, oneshot};

use crate::app::layout;
use crate::domain::arrange::Arranger;
use crate::domain::page::FromPage;
use crate::domain::ports::{Later, SpeechEvent, SpeechSink};

use crate::domain::talk::{Looking, Planning, Reason, Want};

use super::{About, Held, Listened, Looked, Msg, PageOut, Sayed, Started, Took};

#[derive(Debug, Clone)]
pub(crate) struct Handle {
    inbox: mpsc::Sender<Msg>,
    stop: mpsc::Sender<oneshot::Sender<()>>,
    /// Sets out new diagrams, if there is one.
    arranger: Option<Arc<dyn Arranger>>,
}

impl Handle {
    pub(super) fn new(
        inbox: mpsc::Sender<Msg>,
        stop: mpsc::Sender<oneshot::Sender<()>>,
        arranger: Option<Arc<dyn Arranger>>,
    ) -> Self {
        Self {
            inbox,
            stop,
            arranger,
        }
    }

    /// A message to a session that has gone is dropped; its askers then hear the call ended.
    async fn send(&self, msg: Msg) {
        self.inbox.send(msg).await.ok();
    }

    // These send before they return, so that a cancel sent afterwards arrives afterwards. The
    // answer comes on the receiver; if the session is gone it is closed, which means "ended".

    pub(crate) async fn start(&self) -> oneshot::Receiver<Started> {
        let (reply, answer) = oneshot::channel();
        self.send(Msg::Start { reply }).await;
        answer
    }

    pub(crate) async fn listen(&self, call: u64) -> oneshot::Receiver<Listened> {
        let (reply, answer) = oneshot::channel();
        self.send(Msg::Listen { call, reply }).await;
        answer
    }

    pub(crate) async fn say(
        &self,
        call: u64,
        text: String,
        draw: Vec<Want>,
        reasons: Vec<Reason>,
    ) -> oneshot::Receiver<Sayed> {
        let (reply, answer) = oneshot::channel();
        self.send(Msg::Say {
            call,
            text,
            boxes: draw,
            reasons,
            reply,
        })
        .await;
        answer
    }

    pub(crate) async fn plan(&self, planning: Planning) -> oneshot::Receiver<Took> {
        // Asked here and not in the session, which has the voice to keep going meanwhile.
        let set_out = match (&self.arranger, layout::question(&planning.text)) {
            (Some(arranger), Some(question)) => arranger.arrange(question).await,
            _ => None,
        };
        let (reply, answer) = oneshot::channel();
        self.send(Msg::Plan {
            planning,
            set_out,
            reply,
        })
        .await;
        answer
    }

    pub(crate) async fn look(&self, call: u64, asked: Looking) -> oneshot::Receiver<Looked> {
        let (reply, answer) = oneshot::channel();
        self.send(Msg::Look { call, asked, reply }).await;
        answer
    }

    pub(crate) async fn end(&self) -> oneshot::Receiver<()> {
        let (done, ended) = oneshot::channel();
        self.send(Msg::End { done }).await;
        ended
    }

    /// The agent gave up on a `listen` or `say`, or never got its answer.
    pub(crate) async fn cancel(&self, call: u64) {
        self.send(Msg::Cancel { call }).await;
    }

    pub(crate) async fn page_connected(&self, page: u64, sender: mpsc::Sender<PageOut>) {
        self.send(Msg::PageConnected { page, sender }).await;
    }

    pub(crate) async fn page_gone(&self, page: u64) {
        self.send(Msg::PageGone { page }).await;
    }

    pub(crate) async fn page_message(&self, page: u64, message: FromPage) {
        self.send(Msg::FromPage { page, message }).await;
    }

    pub(crate) async fn microphone(&self, page: u64, samples: Vec<i16>) {
        self.send(Msg::Microphone { page, samples }).await;
    }

    pub(crate) async fn hook_asks(&self, hook: u64, about: About) -> Option<Held> {
        let (reply, answer) = oneshot::channel();
        self.send(Msg::HookAsks { hook, reply, about }).await;
        answer.await.ok().flatten()
    }

    pub(crate) async fn hook_acks(&self, hook: u64) {
        self.send(Msg::HookAcks { hook }).await;
    }

    pub(crate) async fn hook_dies(&self, hook: u64) {
        self.send(Msg::HookDies { hook }).await;
    }

    pub(crate) async fn forgot(&self) {
        self.send(Msg::Forgot).await;
    }

    /// Ends the call, if there is one, and then the session.
    pub(crate) async fn shutdown(&self) {
        let (done, ended) = oneshot::channel();
        if self.stop.send(done).await.is_ok() {
            ended.await.ok();
        }
    }
}

impl SpeechSink for Handle {
    fn speech(&self, event: SpeechEvent) -> Later<'_> {
        Box::pin(self.send(Msg::Speech(event)))
    }
}
