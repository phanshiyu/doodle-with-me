//! The calls.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

use crate::agent::{self, HOOK};
use crate::mcp::{Mcp, Scratch, pause};
use crate::page::{Got, Page, get, open_link, split, upgrade};
use crate::speech::CRASH;

pub(crate) fn app() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_doodle-with-me"))
}

/// Phrases of the fake speech process.
pub(crate) const QUEUE: usize = 0;
pub(crate) const NOD: usize = 1;
pub(crate) const NOT_THERE: usize = 2;
pub(crate) const STOP_THAT: usize = 3;
const MINE: usize = 4;
const THEIRS: usize = 5;

pub(crate) fn number(value: &Value, field: &str) -> u64 {
    value.get(field).and_then(Value::as_u64).unwrap_or(u64::MAX)
}

pub(crate) fn hook(scratch: &Scratch, session: &str) -> String {
    let mut command = Command::new(app());
    command.env("TMPDIR", scratch.0.join("tmp"));
    agent::hook(command, &agent::input(session))
}

/// Starts a call and joins it from the page.
pub(crate) fn call(mcp: &mut Mcp, scratch: &Scratch, n: usize) -> Option<(Page, String, String)> {
    let start = mcp.tool("start", &json!({}));
    let link = scratch.link(n);
    let (host, cookie) = open_link(&link);
    let mut page = Page::socket(&host, &cookie)?;
    page.join();
    assert_eq!(mcp.result(start), json!({ "joined": true }));
    Some((page, host, cookie))
}

/// Sends the `progress` and `played` of a sentence that has all arrived.
fn play(page: &Page, sentence: u64, shapes: &[&str]) {
    page.send(&json!({
        "type": "progress", "sentence": sentence, "played_ms": 60_000, "finished": shapes,
    }));
    page.send(&json!({ "type": "played", "sentence": sentence }));
}

/// What keeps the page to this computer and this call.
fn guarded(scratch: &Scratch, host: &str, cookie: &str) {
    let (_, spent) = split(&scratch.link(0));
    assert_eq!(get(host, &spent, "").status, 403, "the code works once");
    assert_eq!(get(host, "/", "").status, 403, "no cookie");
    let with = format!("Cookie: {cookie}\r\n");
    let index = get(host, "/", &with);
    assert_eq!(index.status, 200);
    assert!(
        index
            .head
            .contains("content-security-policy: default-src 'self';")
    );
    assert!(String::from_utf8_lossy(&index.body).contains("<div id=\"root\">"));
    assert_eq!(get(host, "/../Cargo.toml", &with).status, 404);
    let other = upgrade(host, "http://example.com", cookie).1;
    assert_eq!(other, 403, "another origin");
    let origin = format!("http://{host}");
    assert_eq!(upgrade(host, &origin, "doodle=1").1, 403, "a wrong cookie");
    let port = host.rsplit_once(':').map_or("", |(_, port)| port);
    let named = format!("localhost:{port}");
    assert_eq!(get(&named, "/", &with).status, 403, "another host name");
}

/// Without a browser the agent gets the link at once, on the port that was asked for.
pub(crate) fn the_link_is_handed_over() -> Option<()> {
    let scratch = Scratch::new("link");
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|free| free.local_addr())
        .ok()?
        .port();
    let mut command = scratch.app(&app(), "a");
    command
        .arg("--no-browser")
        .arg("--port")
        .arg(port.to_string());
    let mut mcp = Mcp::start(command)?;
    mcp.hello();
    let start = mcp.tool("start", &json!({}));
    let first = mcp.result(start);
    assert_eq!(first.get("joined"), Some(&json!(false)));
    let link = first.get("link")?.as_str()?;
    assert!(link.starts_with(&format!("http://127.0.0.1:{port}/?code=")));
    assert!(!scratch.0.join("links").exists(), "no browser was opened");
    let (host, cookie) = open_link(link);
    let mut page = Page::socket(&host, &cookie)?;
    page.join();
    let start = mcp.tool("start", &json!({}));
    assert_eq!(mcp.result(start), json!({ "joined": true }));
    mcp.finish();
    Some(())
}

pub(crate) fn a_whole_call() -> Option<()> {
    let scratch = Scratch::new("call");
    let mut mcp = Mcp::start(scratch.app(&app(), "a"))?;
    mcp.hello();
    assert_eq!(hook(&scratch, "a"), "", "no call, no words");
    let (mut page, host, cookie) = call(&mut mcp, &scratch, 0)?;
    guarded(&scratch, &host, &cookie);

    // Words in.
    let listen = mcp.tool("listen", &json!({}));
    page.say(QUEUE, 700);
    let heard = mcp.result(listen);
    assert_eq!(
        heard,
        json!({
            "said": "Add a queue.",
            "heard_of_you": "",
            "first": "say 2 to 6 words alone, no drawing, then the rest",
        })
    );
    let caption = page.message("caption");
    assert_eq!(caption.get("who"), Some(&json!("you")));

    // Two sentences and a box out.
    let first = mcp.tool(
        "say",
        &json!({
            "text": "Here is the queue.",
            "draw": [{ "kind": "box", "label": "Queue", "colour": "yellow", "on_word": "queue" }],
        }),
    );
    let second = mcp.tool(
        "say",
        &json!({ "text": "Jobs wait in it until a worker is free." }),
    );
    assert_eq!(mcp.result(first).get("queued"), Some(&json!(true)));
    assert_eq!(mcp.result(second).get("queued"), Some(&json!(true)));
    let say = page.message("say");
    let one = number(&say, "sentence");
    let stroke = say.pointer("/strokes/0").cloned().unwrap_or_default();
    assert_eq!(stroke.pointer("/mark/label"), Some(&json!("Queue")));
    assert_eq!(number(&stroke, "start_ms"), 300, "on the fourth word");
    let shape = stroke
        .pointer("/mark/shape")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    page.message("say_done");
    let next = page.message("say");
    let two = number(&next, "sentence");
    assert!(two > one);
    let got = page.until("the sound", |seen| {
        seen.iter()
            .any(|g| matches!(g, Got::Voice { sentence, .. } if *sentence == two))
    });
    assert!(got.contains(&Got::Voice {
        sentence: one,
        samples: 1_600
    }));
    play(&page, one, &[&shape]);

    // A nod ducks and carries on.
    page.say(NOD, 500);
    assert_eq!(number(&page.message("duck"), "sentence"), two);
    assert_eq!(number(&page.message("resume"), "sentence"), two);
    assert!(!page.has("stop"), "a nod never stops");

    // Words stop it, and the next say tells the agent.
    page.send(&json!({ "type": "progress", "sentence": two, "played_ms": 350, "finished": [] }));
    page.say(NOT_THERE, 600);
    page.message("duck");
    assert_eq!(number(&page.message("stop"), "sentence"), two);
    page.send(&json!({ "type": "stopped", "sentence": two, "played_ms": 420, "finished": [] }));
    pause(1_200);
    let cut = mcp.tool("say", &json!({ "text": "So that is that." }));
    assert_eq!(
        mcp.result(cut),
        json!({
            "cut_in": true,
            "said": "No, not there.",
            "heard_of_you": "Here is the queue. Jobs wait in it",
        })
    );
    assert!(!page.has("say"), "it said nothing");

    hooked(&mut mcp, &scratch, &page);
    end(mcp, &scratch, &mut page, &host);
    Some(())
}

/// Everything the app made is taken away, given a moment.
fn nothing_left(scratch: &Scratch) {
    for _ in 0..50 {
        if scratch.leftovers().is_empty() {
            return;
        }
        pause(100);
    }
    assert_eq!(scratch.leftovers(), Vec::<String>::new());
}

/// Asks until there is an answer: how long a turn takes depends on the computer.
fn once_said(mut ask: impl FnMut() -> String) -> String {
    (0..200)
        .map(|_| {
            pause(100);
            ask()
        })
        .find(|answer| !answer.is_empty() && answer != HOOK.trim_end() && answer != HOOK)
        .unwrap_or_default()
}

/// Words said while the agent is busy reach it through the hook, once.
fn hooked(mcp: &mut Mcp, scratch: &Scratch, page: &Page) {
    page.say(STOP_THAT, 600);
    // The hook has to be a child of the app's parent: this program.
    // It says nothing until the app has decided that they finished, which takes a second or so.
    let printed = once_said(|| hook(scratch, "a"));
    let decision: Value = serde_json::from_str(&printed).unwrap_or_default();
    assert_eq!(
        decision.pointer("/hookSpecificOutput/permissionDecision"),
        Some(&json!("deny")),
        "{printed}"
    );
    assert!(printed.contains("Stop that."), "{printed}");
    assert_eq!(hook(scratch, "a"), "", "told once");
    // The hook took the words and nothing was said since, so the first listen is ended to say
    // they still need an answer. The next one waits.
    let listen = mcp.tool("listen", &json!({}));
    let reminder = mcp.result(listen);
    // The words the refused `say` took are still unanswered too.
    assert_eq!(
        reminder.get("answer_first"),
        Some(&json!("No, not there. Stop that."))
    );
    assert_eq!(reminder.get("said"), None);
    let listen = mcp.tool("listen", &json!({}));
    // A cancelled listen gets no answer and takes nothing.
    mcp.write(&format!(
        r#"{{"jsonrpc":"2.0","method":"notifications/cancelled","params":{{"requestId":{listen}}}}}"#
    ));
    page.say(QUEUE, 600);
    let listen = mcp.tool("listen", &json!({}));
    assert_eq!(mcp.result(listen).get("said"), Some(&json!("Add a queue.")));
    // Nothing has been said back, so the next tool is held once to ask for a word first.
    let printed = hook(scratch, "a");
    assert!(printed.contains("waiting in silence"), "{printed}");
    assert_eq!(hook(scratch, "a"), "", "the tool runs the second time");
}

fn end(mut mcp: Mcp, scratch: &Scratch, page: &mut Page, host: &str) {
    let end = mcp.tool("end", &json!({}));
    assert_eq!(mcp.result(end), json!({ "ended": true }));
    while page.message("call").get("state") != Some(&json!("ended")) {}
    let listen = mcp.tool("listen", &json!({}));
    assert_eq!(mcp.result(listen), json!({ "ended": true }));
    assert!(
        std::net::TcpStream::connect(host).is_err(),
        "the port is shut"
    );
    assert_eq!(scratch.leftovers(), Vec::<String>::new());
    saved(&scratch.0.join("project/.doodle-with-me"));
    mcp.finish();
}

fn saved(folder: &Path) {
    let read = |name: &str| std::fs::read_to_string(folder.join(name)).unwrap_or_default();
    assert_eq!(read(".gitignore"), "*\n");
    let words = read("call-1/words.jsonl");
    assert!(
        words.contains(r#"{"who":"you","text":"Add a queue."}"#),
        "{words}"
    );
    assert!(words.contains(r#"{"who":"agent","text":"Here is the queue."}"#));
    assert!(read("call-1/board.json").contains(r#""label":"Queue""#));
}

pub(crate) fn a_second_tab_takes_over() -> Option<()> {
    let scratch = Scratch::new("tabs");
    let mut mcp = Mcp::start(scratch.app(&app(), "a"))?;
    mcp.hello();
    let (mut first, host, cookie) = call(&mut mcp, &scratch, 0)?;
    let said = mcp.tool(
        "say",
        &json!({ "text": "One two three.", "draw": [{ "kind": "box", "label": "Left" }] }),
    );
    assert_eq!(mcp.result(said).get("queued"), Some(&json!(true)));
    first.message("say");
    let mut second = Page::socket(&host, &cookie)?;
    first.until("the close", |seen| seen.contains(&Got::Closed(4001)));
    let board = second.message("board");
    assert_eq!(board.get("shapes"), Some(&json!([])), "half drawn is gone");
    assert_eq!(second.message("call").get("state"), Some(&json!("waiting")));
    second.send(&json!({ "type": "join" }));
    second.message("call");
    second.send(&json!({ "type": "hang_up" }));
    while second.message("call").get("state") != Some(&json!("ended")) {}
    let listen = mcp.tool("listen", &json!({}));
    assert_eq!(mcp.result(listen), json!({ "ended": true }));
    nothing_left(&scratch);
    mcp.finish();
    Some(())
}

pub(crate) fn speech_dies_and_a_new_call_follows() -> Option<()> {
    let scratch = Scratch::new("again");
    let mut mcp = Mcp::start(scratch.app(&app(), "a"))?;
    mcp.hello();
    let (mut page, host, _) = call(&mut mcp, &scratch, 0)?;
    let said = mcp.tool("say", &json!({ "text": "One." }));
    assert_eq!(mcp.result(said).get("queued"), Some(&json!(true)));
    // Long enough for the process to take it for a crash and not for its first sound.
    pause(500);
    page.start_saying(CRASH);
    // The app stops what was unfinished as soon as the process is gone.
    page.message("stop");
    page.stop_saying();
    // The new one needs a moment before it listens.
    pause(1_000);
    // The new process counts sound from nothing, and the app still takes its turns.
    let cut = mcp.tool(
        "say",
        &json!({ "text": "Two.", "draw": [{ "kind": "box", "label": "Store" }] }),
    );
    let cut = mcp.result(cut);
    assert_eq!(cut.get("cut_in"), Some(&json!(true)), "{cut}");
    // Nobody objected: the box is not said, but it is still drawn, and the agent is told so.
    assert_eq!(
        cut.get("still_drawing"),
        Some(&json!(["\"Store\""])),
        "{cut}"
    );
    assert_eq!(cut.get("not_drawn"), None, "{cut}");
    let listen = mcp.tool("listen", &json!({}));
    page.say(QUEUE, 700);
    assert_eq!(mcp.result(listen).get("said"), Some(&json!("Add a queue.")));
    let end = mcp.tool("end", &json!({}));
    assert_eq!(mcp.result(end), json!({ "ended": true }));
    assert!(std::net::TcpStream::connect(&host).is_err());
    // A second call, in the same app.
    let (mut page, _, _) = call(&mut mcp, &scratch, 1)?;
    let said = mcp.tool("say", &json!({ "text": "Three." }));
    assert_eq!(mcp.result(said).get("queued"), Some(&json!(true)));
    assert!(
        number(&page.message("say"), "sentence") > 1,
        "numbers go on"
    );
    mcp.finish();
    nothing_left(&scratch);
    Some(())
}

pub(crate) fn two_agents() -> Option<()> {
    let mine = Scratch::new("mine");
    let theirs = Scratch::new("theirs");
    // One temporary folder, so that each hook sees both apps.
    let agent_for = |scratch: &Scratch, session: &str| {
        let started = scratch.app(&app(), session);
        let mut command = Command::new(std::env::current_exe().unwrap_or_default());
        command.arg("agent").arg(app()).args(started.get_args());
        command
            .current_dir(scratch.0.join("project"))
            .env("TMPDIR", mine.0.join("tmp"))
            .env("CLAUDE_CODE_SESSION_ID", session);
        Mcp::start(command)
    };
    let mut a = agent_for(&mine, "a")?;
    let mut b = agent_for(&theirs, "b")?;
    a.hello();
    b.hello();
    let (page_a, _, _) = call(&mut a, &mine, 0)?;
    let (page_b, _, _) = call(&mut b, &theirs, 0)?;
    page_a.say(MINE, 600);
    page_b.say(THEIRS, 600);
    let ask = |agent: &mut Mcp, session: &str| {
        agent.write(&format!("{HOOK}{session}"));
        agent.line()
    };
    // The words go by process, so a changed session id, as after /clear, makes no difference.
    let heard = once_said(|| ask(&mut b, "after-clear"));
    assert!(
        heard.contains(THEIRS_WORDS) && !heard.contains(MINE_WORDS),
        "{heard}"
    );
    let heard = once_said(|| ask(&mut a, "b"));
    assert!(
        heard.contains(MINE_WORDS) && !heard.contains(THEIRS_WORDS),
        "{heard}"
    );
    assert_eq!(ask(&mut a, "a"), HOOK, "told once");
    // Somebody with no call of their own hears neither, whatever id they give.
    page_a.say(MINE, 600);
    pause(1_500);
    assert_eq!(hook(&mine, "a"), "");
    a.finish();
    b.finish();
    Some(())
}

const MINE_WORDS: &str = "Only for you.";
const THEIRS_WORDS: &str = "Only for them.";

pub(crate) fn a_signal() -> Option<()> {
    let scratch = Scratch::new("signal");
    let mut mcp = Mcp::start(scratch.app(&app(), "a"))?;
    mcp.hello();
    let (_page, host, _) = call(&mut mcp, &scratch, 0)?;
    assert_eq!(scratch.leftovers().len(), 2, "two sockets' folders");
    let killed = Command::new("/bin/kill")
        .arg(mcp.child.id().to_string())
        .status();
    assert!(killed.is_ok_and(|status| status.success()));
    for _ in 0..500 {
        if matches!(mcp.child.try_wait(), Ok(Some(_))) {
            break;
        }
        pause(10);
    }
    assert!(matches!(mcp.child.try_wait(), Ok(Some(status)) if status.success()));
    assert_eq!(scratch.leftovers(), Vec::<String>::new());
    assert!(std::net::TcpStream::connect(&host).is_err());
    Some(())
}

pub(crate) fn refusals() -> Option<()> {
    let scratch = Scratch::new("refusals");
    let mut command = Command::new(app());
    command.current_dir(scratch.0.join("project"));
    let mut mcp = Mcp::start(command)?;
    mcp.hello();
    let start = mcp.tool("start", &json!({}));
    let answer = mcp.response(start);
    assert_eq!(answer.pointer("/result/isError"), Some(&json!(true)));
    assert!(answer.to_string().contains("--models"), "{answer}");
    let say = mcp.tool("say", &json!({ "text": "hello", "draw": [{}] }));
    assert!(mcp.result(say).to_string().contains("kind"));
    let say = mcp.tool(
        "say",
        &json!({ "text": "hello", "draw": [{ "kind": "box" }] }),
    );
    assert!(mcp.result(say).to_string().contains("needs a label"));
    let odd = mcp.request("resources/list", &json!({}));
    assert_eq!(
        mcp.response(odd).pointer("/error/code"),
        Some(&json!(-32601))
    );
    mcp.finish();
    Some(())
}
